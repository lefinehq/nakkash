//! The scenes the relations compare a scene with, made from its JSON. Each
//! is a function of the scene alone, so a reduction tests the same
//! relation on every candidate, and returns none when the scene does not
//! meet the relation's precondition.
//!
//! Several move a run of the scene's root layers into a composition of the
//! canvas's size, rate and length, with no background, shown in their
//! place by one instance: the longest run in which no layer blends other
//! than normally, lays a finish under it other than normally, filters
//! what is below it, is 3D as the format reads it (written `3d`, or a
//! camera, light or sphere), or collapsed (each reads what is below it in
//! the root), and no parent, matte or
//! input crosses the run's edge.

use std::collections::BTreeMap;

use nakkash_format::compact::{Parts, compact};
use nakkash_format::include::{flatten, split};
use nakkash_format::item::{ItemKind, Role, effect_kind};
use nakkash_format::property::{LAYER, Rest};
use nakkash_format::{Diagnostic, Document, Kind, Layer, Scene, key};
use serde_json::{Map, Value, json};

use super::Other;
use crate::compare::View;
use crate::generate::fits;
use crate::tree::{self, NodeKind};

/// How far [`translate`] moves the frame, across and down, in px.
pub const SHIFT: (i32, i32) = (3, 2);

/// The band [`translate`] leaves out at each edge, in px: what moves in
/// from past the canvas, and an effect's reach near it.
pub const MARGIN: u32 = 32;

/// The setting a finish's mode is written under.
const MODE: &str = "mode";

/// The id of the composition the run moves into, and of its instance.
const RUN: &str = "relation-run";

/// The properties [`rest_explicit`] writes, in the order it tries them.
pub const RESTS: [&str; 3] = ["opacity", "rotate", "scale"];

/// The canvas's size, rate and length in frames, read back through the
/// format.
fn space(scene: &Value) -> Option<((f64, f64), f64, i64)> {
    let document = Document::from_value(scene.clone()).ok()?;
    let root = &document.scene().root;
    let size = (f64::from(root.size.width), f64::from(root.size.height));
    Some((
        size,
        root.fps,
        root.duration.to_frames(root.fps).round() as i64,
    ))
}

/// The scene's root layers.
fn roots(scene: &Value) -> &[Value] {
    scene[key::LAYERS].as_array().map_or(&[], Vec::as_slice)
}

/// The ids of the scene's root layers that meet the rest of the root as
/// the format reads them, so a composition of their own would cut them off
/// from it: those that are 3D (written `3d`, and cameras, lights and
/// spheres, which always are), as a 3D layer meets the root's other 3D
/// layers, lights and camera; and those with a finish laid under them
/// ([`Role::Under`]) by a mode other than normal, as such a finish blends
/// with what is below the layer, which in a composition of its own is
/// nothing.
fn in_space(scene: &Value) -> Vec<String> {
    Document::from_value(scene.clone())
        .map(|document| {
            document
                .scene()
                .root
                .layers
                .iter()
                .filter(|layer| layer.three_d || blends_under(layer))
                .map(|layer| layer.id.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// Whether `layer` has a finish laid under it ([`Role::Under`]) by a mode
/// other than normal.
fn blends_under(layer: &Layer) -> bool {
    layer.finish.iter().any(|item| {
        item.kind.role == Role::Under
            && item.kind.setting(MODE).is_some()
            && item.setting(MODE) != "normal"
    })
}

/// Whether the root layer `layer` may move into a composition: it reads
/// nothing below it in the root and does not meet the rest of the root
/// (`space` lists the ids of those that do, [`in_space`]).
fn movable(layer: &Value, space: &[String]) -> bool {
    let normal = layer[key::BLEND]
        .as_str()
        .is_none_or(|blend| blend == "normal");
    let flag = |key: &str| layer[key] == Value::Bool(true);
    let flat = layer[key::ID]
        .as_str()
        .is_none_or(|id| !space.iter().any(|s| s == id));
    normal
        && flat
        && !flag(key::ADJUST)
        && !flag(key::THREE_D)
        && !flag(key::COLLAPSE)
        && layer.get(key::CAMERA).is_none()
}

/// The longest run of root layers that may move into a composition
/// together, first of the longest: each [`movable`], none naming a layer
/// outside the run and none outside naming one in it, as a parent, matte
/// or input across the run's edge would be cut.
fn run(scene: &Value) -> Option<std::ops::Range<usize>> {
    let layers = roots(scene);
    let list = crate::pointer::Pointer::root().key(key::LAYERS);
    let names: Vec<Vec<usize>> = (0..layers.len())
        .map(|i| {
            let named = crate::refs::layers_named(scene, &layers[i], &list.index(i));
            (0..layers.len())
                .filter(|&j| named.iter().any(|n| layers[j][key::ID] == *n))
                .collect()
        })
        .collect();
    let closed = |r: &std::ops::Range<usize>| {
        (0..layers.len()).all(|i| names[i].iter().all(|j| r.contains(&i) == r.contains(j)))
    };
    let space = in_space(scene);
    let mut best: Option<std::ops::Range<usize>> = None;
    for start in 0..layers.len() {
        for end in start + 1..=layers.len() {
            let r = start..end;
            if !layers[r.clone()].iter().all(|l| movable(l, &space)) {
                break;
            }
            if closed(&r) && best.as_ref().is_none_or(|b| r.len() > b.len()) {
                best = Some(r);
            }
        }
    }
    best
}

/// The scene with a [`run`] of its root layers moved into a composition of
/// the canvas's size, rate and length, and shown in their place by one
/// instance, written as `instance` makes it; none when no run may move,
/// or, when `whole`, when the run is not every root layer.
fn precomp_with(
    scene: &Value,
    whole: bool,
    instance: impl FnOnce(&mut Map<String, Value>),
) -> Option<Value> {
    let run = run(scene)?;
    let layers = roots(scene);
    if whole && run.len() != layers.len() {
        return None;
    }
    let mut out = scene.clone();
    let mut comp = Map::new();
    for written in [key::SIZE, key::FPS, key::DUR, key::SHUTTER] {
        if let Some(value) = scene.get(written) {
            comp.insert(written.to_owned(), value.clone());
        }
    }
    if !comp.contains_key(key::SIZE) {
        let ((w, h), _, _) = space(scene)?;
        comp.insert(key::SIZE.to_owned(), json!(format!("{w}x{h}")));
    }
    comp.insert(
        key::LAYERS.to_owned(),
        Value::from(layers[run.clone()].to_vec()),
    );
    let comps = out
        .as_object_mut()?
        .entry(key::COMPS)
        .or_insert_with(|| json!({}));
    comps
        .as_object_mut()?
        .insert(RUN.to_owned(), Value::Object(comp));
    let mut shown = Map::new();
    shown.insert(key::ID.to_owned(), json!(RUN));
    shown.insert(key::COMP.to_owned(), json!(RUN));
    instance(&mut shown);
    out[key::LAYERS]
        .as_array_mut()?
        .splice(run, [Value::Object(shown)]);
    Some(out)
}

/// A run of the root layers moved into a composition shown in its place
/// with no transform.
pub fn precomp(scene: &Value) -> Option<Other> {
    let scene = precomp_with(scene, false, |_| {})?;
    Some(Other {
        scene,
        view: View::Same,
    })
}

/// Every root layer moved into a composition shown [`SHIFT`] px across and
/// down.
pub fn translate(scene: &Value) -> Option<Other> {
    let ((w, h), _, _) = space(scene)?;
    let (dx, dy) = SHIFT;
    let moved = precomp_with(scene, true, |shown| {
        let at = [w / 2.0 + f64::from(dx), h / 2.0 + f64::from(dy)];
        shown.insert("position".to_owned(), json!(at));
    })?;
    Some(Other {
        scene: moved,
        view: View::Shift {
            dx,
            dy,
            margin: MARGIN,
        },
    })
}

/// The effects `supersample` leaves out, each with why: what they draw
/// depends on the grid of px they run on, not only on the area the
/// layer covers, so twice the px averaged is not the layer at its size.
/// Measured on the first campaign's cases (D103): `bevel`,
/// `polar-coordinates` and `spherize` ([D392]) hold the rule once their
/// features are several px wide; `find-edges` holds it at no size
/// ([D308]).
///
/// [D308]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D308-supersample-leaves-out-find-edges.md
/// [D392]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D392-supersample-leaves-out-spherize.md
pub const ON_THE_GRID: [(&str, &str); 4] = [
    (
        "bevel",
        "lights each px by the slope of the layer's alpha, taken from its \
         neighbours: a stroke a px or two wide has no slope at its size and one \
         at twice it (a 1 px stroke: a mean of 1.24 and 3.6 % past; 6 to 20 px: \
         0.15 and none)",
    ),
    (
        "polar-coordinates",
        "resamples every px of the layer off the grid, which softens each edge \
         by a px of the grid it runs on: twice the px soften it half as much, \
         past the rule where edges are a large share of a small frame (a letter \
         on 62x29 px: a mean of 1.94 and 1.6 % past; 60 px type: 0.24 and \
         0.23 %)",
    ),
    (
        "find-edges",
        "takes each px's slope from the 3x3 px around it, so its lines are a \
         px or two of the grid wide at any size: twice the px draw them half \
         as wide, and the averaged line is half as dark however large the \
         layer (a 25x150 letter: a mean of 4.79 and 5.2 % past; the letter \
         ten times larger: 0.69 and 0.71 %)",
    ),
    (
        "spherize",
        "resamples the disc off the grid and magnifies its middle by pi/2, \
         which softens each edge by ~1.57 px of the grid it runs on: twice \
         the px soften it half as much, past the rule where edges are a large \
         share of a small frame (245x69 rect on 146x57 px: a mean of 1.12 and \
         2.52 % past; 4 times larger: 0.30 and 0.62 %; 10 times: 0.07 and \
         0.01 %)",
    ),
];

/// The shortest repeat of a dash pattern `supersample` compares, in the
/// stroke's own units.
///
/// Dashes, gaps and their caps shorter than that put pieces of one outline
/// within a px of each other, where the rasteriser adds their coverage in
/// the px rather than taking the area they cover together; twice the px
/// part them. A pattern of one 1 px gap with square caps is a mean of 0.5
/// and 0.66 % past, of 0.5 px 0.9 and 1.3 %; one of 2 px, 0.14 and 0.08 %.
pub const LEAST_DASH_REPEAT: f64 = 2.0;

/// The keys of a stroke's dash pattern, in order.
const DASH_KEYS: [&str; 6] = ["dash", "gap", "dash-2", "gap-2", "dash-3", "gap-3"];

/// Whether `value`, any part of a scene, holds an effect of
/// [`ON_THE_GRID`], a non-linear `channel-combiner`
/// (`nonlinear_channel_combiner`), or a stroke whose dash pattern repeats in
/// less than [`LEAST_DASH_REPEAT`] or is animated.
fn drawn_on_the_grid(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            let effect = map
                .get(key::FX)
                .and_then(Value::as_array)
                .is_some_and(|fx| {
                    fx.iter().any(|item| {
                        ON_THE_GRID
                            .iter()
                            .any(|(kind, _)| item.get(*kind).is_some())
                            || item.as_object().is_some_and(nonlinear_channel_combiner)
                    })
                });
            effect
                || fine_dashes(map)
                || point_lit_extrude(map)
                || map.values().any(drawn_on_the_grid)
        }
        Value::Array(items) => items.iter().any(drawn_on_the_grid),
        _ => false,
    }
}

/// Whether `item`, a stroke or anything else, dashes with a pattern that
/// repeats in less than [`LEAST_DASH_REPEAT`], or with one that is
/// animated, whose repeat a frame may take there.
fn fine_dashes(item: &Map<String, Value>) -> bool {
    let animated = item
        .get(key::ANIM)
        .and_then(Value::as_object)
        .is_some_and(|anim| DASH_KEYS.iter().any(|k| anim.contains_key(*k)));
    let repeat: f64 = DASH_KEYS
        .iter()
        .filter_map(|k| item.get(*k).and_then(Value::as_f64))
        .map(f64::abs)
        .sum();
    animated || (repeat > 0.0 && repeat < LEAST_DASH_REPEAT)
}

/// Whether `item`, an effect or anything else, is an `extrude` lit by a
/// point light (its `light-type` is not animated).
///
/// Near the extrusion's vanishing point a px of the grid holds a long run
/// of the solid's depth, and a point light shades each point of it from
/// another side, faster than the px's subsamples follow; twice the px
/// sample that run otherwise. A distant light or none shades it alike all
/// along and holds the rule: a line of type pushed 3000 px back is a mean
/// of 0.22 and 0.33 % past lit by either, and 2.73 and 0.57 % by a point
/// light (300 px back: 0.03 and none past by all three).
fn point_lit_extrude(item: &Map<String, Value>) -> bool {
    item.contains_key("extrude") && item.get("light-type").and_then(Value::as_str) == Some("point")
}

/// Whether `item`, an effect in an `fx` list, is a `channel-combiner` whose
/// conversion is non-linear or discontinuous across anti-aliased edge
/// mixtures ([D431]).
///
/// Anti-aliasing at 1× mixes adjacent fills and strokes inside one pixel
/// before `channel-combiner` runs, whereas at 2× the colours stay on
/// separate subpixels and are averaged afterward. Non-linear and
/// discontinuous modes — colour-space conversions other than `rgb-to-yuv`,
/// scalar sources other than `{red, green, blue, luminance}` (and
/// non-inverted `alpha` into `alpha`/`alpha-only`), HLS or alpha
/// destinations (including the default `to: "lightness"`), and
/// `solid-alpha: "on"` — jump by 100–253 levels along colour or alpha
/// boundaries and break `supersample` on small frames (repro `2d91595d531d`:
/// a mean of 0.52 at 1×, dropping to 0.25 at 2×, 0.06 at 4× and 0.02 at
/// 10×). Linear modes commute with 2 × 2 averaging and stay compared.
///
/// [D431]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D431-supersample-leaves-out-non-linear-channel-combiner.md
fn nonlinear_channel_combiner(item: &Map<String, Value>) -> bool {
    let Some(from) = item.get("channel-combiner").and_then(Value::as_str) else {
        return false;
    };
    if item.get("solid-alpha").and_then(Value::as_str) == Some("on") {
        return true;
    }
    if from == "rgb-to-yuv" {
        return false;
    }
    let to = item
        .get("to")
        .and_then(Value::as_str)
        .unwrap_or("lightness");
    let inverted = item.get("inverted").and_then(Value::as_str) == Some("on");
    if from == "alpha" && !inverted && matches!(to, "alpha" | "alpha-only") {
        return false;
    }
    let linear_from = matches!(from, "red" | "green" | "blue" | "luminance");
    let linear_to = matches!(
        to,
        "red"
            | "green"
            | "blue"
            | "red-only"
            | "green-only"
            | "blue-only"
            | "lightness-only"
            | "saturation-only"
    );
    !(linear_from && linear_to)
}

/// Whether the root's camera draws a 3D layer: one of the root, or of a
/// composition a collapsed instance draws, through any chain of them.
///
/// Twice the px double a layer's width and height, not its depth: the
/// doubled instance is 2D, and a `scale-z` on it does not reach through a
/// 2D collapsed instance below it. The camera, twice as far back, then sees
/// a solid half as deep (a sphere of 100 px under a 2D collapsed instance
/// on 64x97 px: the camera is inside it at its size and outside it at
/// twice it). An uncollapsed composition draws its 3D layers through its
/// own camera, on its own px, and stays.
fn drawn_in_depth(scene: &Value) -> bool {
    fn reaches(scene: &Scene, layers: &[Layer], depth: usize) -> bool {
        depth <= MOST_NESTING
            && layers.iter().any(|layer| {
                layer.three_d
                    || (layer.collapse
                        && scene
                            .drawn(layer)
                            .is_some_and(|inner| reaches(scene, inner, depth + 1)))
            })
    }
    Document::from_value(scene.clone())
        .is_ok_and(|document| reaches(document.scene(), &document.scene().root.layers, 0))
}

/// The deepest chain of collapsed instances [`drawn_in_depth`] follows; a
/// valid scene has no cycle, and this bounds one that slipped through.
const MOST_NESTING: usize = 64;

/// Every root layer moved into a composition shown at twice its size on a
/// canvas twice the size; none when the scene draws something of
/// [`ON_THE_GRID`], a non-linear `channel-combiner`
/// (`nonlinear_channel_combiner`, [D431]), dashes finer than
/// [`LEAST_DASH_REPEAT`] or an extrusion a point light shades
/// (`point_lit_extrude`), and none when its camera draws a 3D layer
/// (`drawn_in_depth`). The instance collapses its composition, so its
/// outlines are drawn at twice their size: an uncollapsed one, magnified,
/// is drawn as its own px and resampled ([D122]), which is not the same
/// drawing at a finer grid.
///
/// [D122]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D122-an-uncollapsed-composition-is-drawn-on-its-own-px-and.md
/// [D431]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D431-supersample-leaves-out-non-linear-channel-combiner.md
pub fn supersample(scene: &Value) -> Option<Other> {
    if drawn_on_the_grid(scene) || drawn_in_depth(scene) {
        return None;
    }
    let ((w, h), _, _) = space(scene)?;
    let mut doubled = precomp_with(scene, true, |shown| {
        shown.insert("scale".to_owned(), json!([2, 2]));
        shown.insert("position".to_owned(), json!([w, h]));
        shown.insert("collapse".to_owned(), json!(true));
    })?;
    doubled[key::SIZE] = json!(format!("{}x{}", 2.0 * w, 2.0 * h));
    Some(Other {
        scene: doubled,
        view: View::Half,
    })
}

/// The effects that multiply what their layer drew by a gain one of their
/// parameters sets, each with that parameter, the most of it `quality`
/// compares, and why ([D274], [D341]). The layer is drawn in 8 bits `fast`
/// and in floats `precise`, so the effect multiplies the level of rounding
/// between them by its gain too; past that most, the rule's 2 levels do not
/// hold however carefully the 8 bits round. An effect with several such
/// parameters multiplies by the gain of each, so the shares its values are
/// of their mosts add up ([D375]).
///
/// [D274]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D274-a-layer-laid-by-a-steep-blend-is-drawn-in-floats.md
/// [D341]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D341-quality-leaves-out-what-a-level-s-rounding-moves-past-its-rule.md
/// [D375]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D375-a-grade-is-one-effect-on-light-of-gamma-2-4.md
pub const GAINS: [(&str, &str, f64, &str); 10] = [
    (
        "light-burst",
        "intensity",
        1185.0,
        "draws the mean of 32 samples along each ray times `intensity` in \
         percent, twice that when `straight` and up to 1.35 times that with \
         `halo`; the mean evens out \
         much of the rounding, so text under rays of 4000 % is within 2 \
         levels of `precise`, under 8000 % 4 levels and under 24464 % 9 \
         (the most is a gain of 32)",
    ),
    (
        "sharpen",
        "amount",
        150.0,
        "moves each px from the mean of its four neighbours by `amount` in \
         percent of the difference, so a level of rounding in the px and its \
         neighbours moves it by up to 1 + 2 × `amount` / 100 levels: a half \
         level stays within 2 up to 150 %. Measured: blurred text under 150 % \
         is within 2 levels, under 200 % 3; a sphere under 350 % 2, under \
         2938 % 18",
    ),
    (
        "grade",
        "exposure",
        2.9,
        "multiplies levels by 2^(value / 2.4), less towards white: a half level \
         becomes 1.2 at 1, 1.6 at 2 and 2.1 at 3",
    ),
    (
        "grade",
        "temperature",
        5.6,
        "multiplies red's light by 2^value and divides blue's by it: a \
         half level becomes 1.1 at 3",
    ),
    (
        "grade",
        "magenta",
        8.6,
        "divides green's light by 2^value: a half level becomes 0.8 \
         at 3",
    ),
    (
        "grade",
        "contrast",
        7.6,
        "turns the levels about the middle by a slope of 1 + 0.22 × value: a \
         half level becomes 0.7 at 2",
    ),
    (
        "grade",
        "highlights",
        3.0,
        "bends the upper levels: a half level becomes 1 at 1.5",
    ),
    (
        "grade",
        "shadows",
        1.75,
        "lifts the lower levels, by the most at black: a half level becomes 1.6 \
         at 1.5",
    ),
    (
        "grade",
        "whites",
        4.8,
        "multiplies the light of the brightest colours: a half level becomes \
         0.8 at 1.5",
    ),
    (
        "grade",
        "vibrance",
        1.87,
        "moves the channels of a pale colour apart: a half level becomes 1.1 at \
         1",
    ),
];

/// The effects whose drawing jumps where a level read from pixels crosses
/// a value, each with why ([D341], [D364]). A level `fast` rounds within a
/// half of one `precise` keeps can sit on either side of that value, so a px
/// takes another branch, however close the two levels are.
///
/// [D341]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D341-quality-leaves-out-what-a-level-s-rounding-moves-past-its-rule.md
/// [D364]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D364-quality-compares-premultiplied-channels-and-skips-alpha-cuts.md
pub const CUTS: [(&str, &str); 4] = [
    (
        "time-displace",
        "takes each px from the moment its map's luminance names, rounded to a \
         step of 1/`resolution` s: a luminance on a step's edge names the next \
         moment, which may be past the layer and draw nothing (a sphere under a \
         sphere's map: 2 px 255 levels apart)",
    ),
    (
        "contour-strokes",
        "traces where the layer's level crosses `threshold` and strokes that \
         line: where the level changes slowly, a half level moves the line by \
         a share of a px, which an anti-aliased stroke shows as tens of levels \
         (a sphere of 15 px: 71 levels). One that follows a mask's outline \
         (`source` `outline`) reads no level and is compared",
    ),
    (
        "bevel",
        "builds its distance transform from a binary cut at alpha >= 0.5: an \
         anti-aliased edge px near 0.5 flips across the cut between `fast` and \
         `precise`, shifting the bevel slope by a whole px (text under bevel 1: \
         18 levels)",
    ),
    (
        "extrude",
        "builds its extruded solid's signed distance field from a binary cut at \
         alpha >= 0.5: an anti-aliased edge px near 0.5 flips across the cut \
         between `fast` and `precise`, moving the lit wall (a sphere under \
         extrude 1: 16 levels)",
    ),
];

/// The most gain lights may give a lit 3D layer's colour that `quality`
/// compares ([D309]). Shading multiplies a px's straight colour by
/// `ambient` times the ambient lights' intensity plus `diffuse` times the
/// others' (each light's colour at most 1), and the straight colour of a
/// faint edge px is its 8-bit level over its alpha: a level of rounding
/// between `fast` and `precise` there comes out times that gain. Measured
/// on stroked 3D text: a gain of 2 (ambient 2, a point light of 2, ambient
/// and point light of 1 each) is within 2 levels; 3 (ambient 3, two ambient
/// lights of 1.5, a point light of 3, or `ambient` 3 on the layer) is 3
/// levels apart, 4 is 4, 8 is 8.
///
/// [D309]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D309-quality-leaves-out-lights-that-multiply-a-level-past-its-rule.md
pub const MOST_LIGHT_GAIN: f64 = 2.0;

/// The scene itself, to be drawn `fast`, unless an effect of [`GAINS`] in it
/// is set past its most at any of its keys, its lights shade a layer by more
/// than [`MOST_LIGHT_GAIN`], or it holds an effect of [`CUTS`] that reads a
/// level, a `grade` steep near black, or a `glass` past its rounding gain
/// ([D394]).
///
/// [D394]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D394-quality-leaves-out-glass-past-its-rounding-gain.md
pub fn fast(scene: &Value) -> Option<Other> {
    if past_most(scene) > 1.0
        || light_gain(scene) > MOST_LIGHT_GAIN
        || cut_by_a_level(scene)
        || steep_near_black(scene)
        || steep_glass(scene)
    {
        return None;
    }
    Some(Other {
        scene: scene.clone(),
        view: View::Same,
    })
}

/// How far past its most an effect of [`GAINS`] in `value`, any part of a
/// scene, is set: the shares its parameters' values are of their mosts,
/// written or at any key of them animated, summed for each kind of effect.
fn past_most(value: &Value) -> f64 {
    let own = |item: &Map<String, Value>| -> f64 {
        GAINS
            .iter()
            .filter(|(kind, ..)| item.contains_key(*kind))
            .fold(BTreeMap::new(), |mut sums, (kind, param, most, _)| {
                let share = values_of(item, kind, param)
                    .map(|v| v.abs() / most)
                    .fold(0.0, f64::max);
                *sums.entry(*kind).or_insert(0.0) += share;
                sums
            })
            .into_values()
            .fold(0.0, f64::max)
    };
    match value {
        Value::Object(map) => map.values().map(past_most).fold(own(map), f64::max),
        Value::Array(items) => items.iter().map(past_most).fold(0.0, f64::max),
        _ => 0.0,
    }
}

/// Every number the effect `item` of `kind` gives its parameter `param`: by
/// name or as the effect's own value, written or at any key of it animated.
fn values_of(item: &Map<String, Value>, kind: &str, param: &str) -> impl Iterator<Item = f64> {
    let primary = effect_kind(kind).and_then(ItemKind::primary_name) == Some(param);
    let anim = item.get(key::ANIM).and_then(Value::as_object);
    let names = [Some(param), primary.then_some(kind)];
    let (mut written, mut keyed) = (Vec::new(), Vec::new());
    names.into_iter().flatten().for_each(|name| {
        written.extend(item.get(name));
        keyed.extend(
            anim.and_then(|anim| anim.get(name))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|key| key.get(1)),
        );
    });
    written.into_iter().chain(keyed).filter_map(Value::as_f64)
}

/// Whether `value`, any part of a scene, holds a `grade` that is steep near
/// black ([D375]): `saturation` past 1 spreads the channels of a colour by
/// a gain on its light, and `blacks` below 0 takes light away, and the
/// levels of light near black lie so far apart that half a level there
/// becomes 11 at a `saturation` of 1.2, 27 at 2, and 5 to 7 with `blacks`
/// below 0.
///
/// [D375]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D375-a-grade-is-one-effect-on-light-of-gamma-2-4.md
fn steep_near_black(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            (map.contains_key("grade")
                && (values_of(map, "grade", "saturation").any(|v| v > 1.0)
                    || values_of(map, "grade", "blacks").any(|v| v < 0.0)))
                || map.values().any(steep_near_black)
        }
        Value::Array(items) => items.iter().any(steep_near_black),
        _ => false,
    }
}

/// Whether `value`, any part of a scene, holds a `glass` effect inside an
/// `fx` list whose bump slope, refraction or lighting amplifies half a level
/// of 8-bit input rounding past two levels ([D394]).
///
/// [D394]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D394-quality-leaves-out-glass-past-its-rounding-gain.md
fn steep_glass(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            let hit = map
                .get(key::FX)
                .and_then(Value::as_array)
                .is_some_and(|fx| {
                    fx.iter().any(|item| {
                        item.as_object()
                            .is_some_and(|obj| obj.contains_key("glass") && glass_past_rule(obj))
                    })
                });
            hit || map.values().any(steep_glass)
        }
        Value::Array(items) => items.iter().any(steep_glass),
        _ => false,
    }
}

/// The rest value of `glass` parameter `name` from `nakkash_format::item::GLASS`,
/// or `fallback` if absent.
fn glass_rest(name: &str, fallback: f64) -> f64 {
    nakkash_format::item::GLASS
        .rows
        .iter()
        .find(|spec| spec.name == name)
        .and_then(|spec| match spec.rest {
            Rest::Value(nakkash_format::Value::Number(n)) => Some(n),
            _ => None,
        })
        .unwrap_or(fallback)
}

/// Whether a single `glass` effect's worst-case written or animated settings
/// amplify half a level of 8-bit input rounding past `quality`'s 2-level rule
/// ([D394]).
///
/// [D394]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D394-quality-leaves-out-glass-past-its-rounding-gain.md
fn glass_past_rule(item: &Map<String, Value>) -> bool {
    let max_abs = |param: &str, fallback: f64| -> f64 {
        values_of(item, "glass", param)
            .map(f64::abs)
            .reduce(f64::max)
            .unwrap_or_else(|| glass_rest(param, fallback).abs())
    };
    let max_pos = |param: &str, fallback: f64| -> f64 {
        values_of(item, "glass", param)
            .map(|v| v.max(0.0))
            .reduce(f64::max)
            .unwrap_or_else(|| glass_rest(param, fallback).max(0.0))
    };
    let min_clamped = |param: &str, fallback: f64, lo: f64, hi: f64| -> f64 {
        values_of(item, "glass", param)
            .map(|v| v.clamp(lo, hi))
            .reduce(f64::min)
            .unwrap_or_else(|| glass_rest(param, fallback).clamp(lo, hi))
    };

    let height = max_abs("height", 20.0);
    let softness = min_clamped("softness", 20.0, 0.0, 500.0);
    let displacement = max_abs("displacement", 100.0);
    let light_intensity = max_pos("light-intensity", 1.0);
    let ambient = max_pos("ambient", 0.2);
    let diffuse = max_pos("diffuse", 0.8);
    let specular = max_pos("specular", 0.4);
    let roughness = min_clamped("roughness", 0.05, 0.005, 1.0);

    let direct_levels = 0.5 * (ambient + (diffuse + specular) * light_intensity);
    let sigma = softness * 0.35 * 0.3;
    let normal_step = height * 0.25 / (1.0 + 1.25 * sigma);
    let shininess = (2.0 / (roughness * roughness)).clamp(2.0, 256.0);
    let refract_levels = 0.5 * normal_step * displacement * 0.25;
    let shade_slope_levels = normal_step
        * (diffuse + specular * (shininess / std::f64::consts::E).sqrt())
        * light_intensity;
    direct_levels + refract_levels + shade_slope_levels > 2.0
}

/// The most gain the lights of `scene` give any lit layer's colour, at any
/// of their keys: the intensities of all its lights summed, times the
/// largest `ambient` or `diffuse` of a layer that is not a light. A light
/// shades the layers of its list and of the compositions collapsed under
/// it, so the scene's sum bounds what reaches each layer; 0 without lights.
fn light_gain(scene: &Value) -> f64 {
    let comps = scene[key::COMPS].as_object();
    let lists = std::iter::once(roots(scene)).chain(
        comps
            .into_iter()
            .flat_map(|comps| comps.values())
            .filter_map(|comp| comp[key::LAYERS].as_array())
            .map(Vec::as_slice),
    );
    let (mut lights, mut taken) = (0.0, 1.0_f64);
    for layer in lists.flatten() {
        match layer.get(key::LIGHT).is_some() {
            true => lights += most_of(layer, "intensity", 1.0),
            false => {
                let material = most_of(layer, "ambient", 1.0).max(most_of(layer, "diffuse", 1.0));
                taken = taken.max(material);
            }
        }
    }
    lights * taken
}

/// The largest magnitude `layer` gives the number `name`, written or at any
/// key of it animated; `rest` when it gives none.
fn most_of(layer: &Value, name: &str, rest: f64) -> f64 {
    let keys = layer[key::ANIM][name]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|keyed| keyed.get(1));
    std::iter::once(&layer[name])
        .chain(keys)
        .filter_map(Value::as_f64)
        .map(f64::abs)
        .reduce(f64::max)
        .unwrap_or(rest)
}

/// Whether `value`, any part of a scene, holds an effect of [`CUTS`] that
/// reads a level: any but a `contour-strokes` following a mask's outline.
fn cut_by_a_level(value: &Value) -> bool {
    let reads_a_level = |item: &Value| {
        CUTS.iter().any(|(kind, _)| item.get(*kind).is_some())
            && item.get("source").and_then(Value::as_str) != Some("outline")
    };
    match value {
        Value::Object(map) => {
            map.get(key::FX)
                .and_then(Value::as_array)
                .is_some_and(|fx| fx.iter().any(reads_a_level))
                || map.values().any(cut_by_a_level)
        }
        Value::Array(items) => items.iter().any(cut_by_a_level),
        _ => false,
    }
}

/// The first instance of the root, or the root layers moved into one, with
/// a `remap` that maps each time of the layer to itself.
pub fn remap_identity(scene: &Value) -> Option<Other> {
    let (_, fps, frames) = space(scene)?;
    let plain = |layer: &Value| {
        layer.get(key::COMP).is_some()
            && [key::SPAN, key::OFFSET, key::STRETCH]
                .iter()
                .all(|k| layer.get(*k).is_none())
            && layer[key::ANIM].get("remap").is_none()
            && layer.get("remap").is_none()
    };
    let mut out = match roots(scene).iter().any(plain) {
        true => scene.clone(),
        false => precomp_with(scene, false, |_| {})?,
    };
    let at = out[key::LAYERS].as_array()?.iter().position(plain)?;
    let end = frames.max(1);
    let track = json!([[0, 0, "linear"], [end, end as f64 / fps]]);
    let layer = out[key::LAYERS][at].as_object_mut()?;
    let anim = layer.entry(key::ANIM).or_insert_with(|| json!({}));
    anim.as_object_mut()?.insert("remap".to_owned(), track);
    Some(Other {
        scene: out,
        view: View::Same,
    })
}

/// The first root layer, and the first of [`RESTS`] it leaves at rest and
/// nothing moves, written at its rest: as a one-key track on a layer with
/// tracks, else as its value.
pub fn rest_explicit(scene: &Value) -> Option<Other> {
    let mut out = scene.clone();
    let layers = out[key::LAYERS].as_array_mut()?;
    for layer in layers.iter_mut() {
        let Value::Object(map) = layer else { continue };
        let content = nakkash_format::CONTENT_KEYS
            .iter()
            .find(|k| map.contains_key(**k))
            .copied();
        let moved = fits::moved(map);
        let animated: Vec<_> = map
            .get(key::ANIM)
            .and_then(Value::as_object)
            .into_iter()
            .flat_map(|anim| anim.keys())
            .filter_map(|name| fits::prop_of(name))
            .collect();
        let free = RESTS.iter().find_map(|name| {
            let prop = fits::prop_of(name)?;
            let open = !map.contains_key(*name)
                && !animated.contains(&prop)
                && !moved.contains(&prop)
                && fits::property(name, map, content.unwrap_or(""))
                && fits::apart(name, map);
            open.then_some((*name, rest(name)?))
        });
        if let Some((name, value)) = free {
            match map.get_mut(key::ANIM).and_then(Value::as_object_mut) {
                Some(anim) => anim.insert(name.to_owned(), json!([[0, value]])),
                None => map.insert(name.to_owned(), value),
            };
            return Some(Other {
                scene: out,
                view: View::Same,
            });
        }
    }
    None
}

/// The rest of the layer property `name`, as a scene writes it, when the
/// registry gives it as a value.
fn rest(name: &str) -> Option<Value> {
    let spec = LAYER.rows.iter().find(|spec| spec.name == name)?;
    match &spec.rest {
        Rest::Value(nakkash_format::Value::Number(n)) => Some(json!(n)),
        Rest::Value(nakkash_format::Value::Point([x, y])) => Some(json!([x, y])),
        _ => None,
    }
}

/// The first layer, at any depth, that does not move over the shutter,
/// with motion blur: no track, entrance or exit on it or what holds it,
/// no composition, text animator or item track in it, nothing timed. A
/// layer seen in 3D, a sphere or a `3d` layer, also needs every camera and
/// light beside it to stand still and to last the whole scene: one that
/// turns or comes on within the shutter changes how the layer is seen or
/// lit over it ([D211]).
///
/// [D211]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D211-motion-blur-blurs-motion-only.md
pub fn still_blur(scene: &Value) -> Option<Other> {
    let layers: Vec<tree::Node> = tree::nodes(scene)
        .into_iter()
        .filter(|node| node.kind == NodeKind::Layer)
        .collect();
    let still = |layer: &Value| {
        let moves = [
            key::ANIM,
            key::IN,
            key::OUT,
            key::ANIMATE,
            key::COMP,
            "remap",
        ]
        .iter()
        .any(|k| layer.get(*k).is_some());
        let parts = tree::under_layer(layer, &crate::pointer::Pointer::root());
        let items_move = parts.iter().any(|node| match node.kind {
            NodeKind::Item(kind) => {
                kind.timed
                    || node
                        .at
                        .get(layer)
                        .is_some_and(|item| item.get(key::ANIM).is_some())
            }
            _ => node.kind == NodeKind::Track,
        });
        !moves && !items_move && layer[key::MBLUR] != Value::Bool(true)
    };
    let mut out = scene.clone();
    for node in layers {
        let layer = node.at.get(scene)?;
        let held_still = ancestors(scene, &node.at)
            .iter()
            .all(|a| still(a) || a[key::MBLUR] == Value::Bool(true));
        let seen_in_3d =
            layer.get(key::SPHERE).is_some() || layer[key::THREE_D] == Value::Bool(true);
        if seen_in_3d && !views_still(scene, &node.at, &still) {
            continue;
        }
        if still(layer) && held_still && layer.get(key::PIVOT).is_none() {
            node.at
                .get_mut(&mut out)?
                .as_object_mut()?
                .insert(key::MBLUR.to_owned(), json!(true));
            return Some(Other {
                scene: out,
                view: View::Same,
            });
        }
    }
    None
}

/// Whether every camera and light in the list of the layer at `at` stands
/// still, as `still` tells, with what holds it, and lasts the whole scene.
fn views_still(
    scene: &Value,
    at: &crate::pointer::Pointer,
    still: &dyn Fn(&Value) -> bool,
) -> bool {
    let Some((list, _)) = at.split_last() else {
        return true;
    };
    let Some(siblings) = list.get(scene).and_then(Value::as_array) else {
        return true;
    };
    let mut views = siblings
        .iter()
        .enumerate()
        .filter(|(_, l)| l.get(key::CAMERA).is_some() || l.get(key::LIGHT).is_some());
    views.all(|(k, view)| {
        let at = list.index(k);
        view.get(key::SPAN).is_none()
            && still(view)
            && ancestors(scene, &at).iter().all(|a| still(a))
    })
}

/// The layers `at` is parented to, in its list, nearest first.
fn ancestors<'a>(scene: &'a Value, at: &crate::pointer::Pointer) -> Vec<&'a Value> {
    let Some((list, _)) = at.split_last() else {
        return Vec::new();
    };
    let Some(siblings) = list.get(scene).and_then(Value::as_array) else {
        return Vec::new();
    };
    let by_id = |id: &str| siblings.iter().find(|l| l[key::ID].as_str() == Some(id));
    let mut out = Vec::new();
    let mut next = at.get(scene).and_then(|l| l[key::PARENT].as_str());
    while let Some(parent) = next.and_then(by_id) {
        if out.len() > siblings.len() {
            break;
        }
        out.push(parent);
        next = parent[key::PARENT].as_str();
    }
    out
}

/// The first root instance with slot values, drawing a copy of its
/// composition with those values written into the slots' defaults.
pub fn override_inline(scene: &Value) -> Option<Other> {
    let mut out = scene.clone();
    let at = roots(scene).iter().position(|layer| {
        layer[key::OVERRIDES]
            .as_object()
            .is_some_and(|o| o.keys().any(|k| k.starts_with('$')))
    })?;
    let layer = &scene[key::LAYERS][at];
    let comp_id = layer[key::COMP].as_str()?;
    let mut comp = scene[key::COMPS][comp_id].clone();
    let overrides = layer[key::OVERRIDES].as_object()?;
    for (slot, value) in overrides.iter().filter(|(k, _)| k.starts_with('$')) {
        let declared = comp[key::SLOTS][&slot[1..]].as_object_mut()?;
        // A slot is declared by one key of its type, which holds its default.
        let default = declared
            .keys()
            .find(|k| SLOT_TYPES.contains(&k.as_str()))?
            .clone();
        declared.insert(default, value.clone());
    }
    let inlined = format!("{comp_id}-inlined");
    out[key::COMPS]
        .as_object_mut()?
        .insert(inlined.clone(), comp);
    let shown = out[key::LAYERS][at].as_object_mut()?;
    shown.insert(key::COMP.to_owned(), json!(inlined));
    let left: Map<String, Value> = overrides
        .iter()
        .filter(|(k, _)| !k.starts_with('$'))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    match left.is_empty() {
        true => shown.remove(key::OVERRIDES),
        false => shown.insert(key::OVERRIDES.to_owned(), Value::Object(left)),
    };
    Some(Other {
        scene: out,
        view: View::Same,
    })
}

/// The keys a slot declares its default under, one per type of value.
const SLOT_TYPES: [&str; 6] = ["color", "number", "point", "text", "image", "video"];

/// The scene written compact, split into its compositions' files, and
/// flattened back.
pub fn roundtrip(scene: &Value) -> Option<Other> {
    let (compacted, _) = compact(scene, Parts::ALL).ok()?;
    let (top, files) = split(&compacted);
    let read = |path: &str| {
        files
            .iter()
            .find(|(file, _)| file == path)
            .map(|(_, comp)| comp.to_string())
            .ok_or_else(|| Diagnostic::new(Kind::Io, format!("no split file `{path}`")))
    };
    let flat = flatten(&top, read).ok()?;
    Some(Other {
        scene: flat,
        view: View::Same,
    })
}

/// The first two neighbours of the root list that may trade places: both
/// blend normally, neither names the other, and neither filters what is
/// below it. Whether their drawings meet is the relation's to observe.
pub fn neighbours(scene: &Value) -> Option<(usize, String, String)> {
    let layers = roots(scene);
    let space = in_space(scene);
    let list = crate::pointer::Pointer::root().key(key::LAYERS);
    let names = |i: usize, other: &Value| {
        let id = other[key::ID].as_str().unwrap_or_default();
        crate::refs::layers_named(scene, &layers[i], &list.index(i))
            .iter()
            .any(|n| n == id)
    };
    (1..layers.len()).find_map(|i| {
        let (a, b) = (&layers[i - 1], &layers[i]);
        let free = movable(a, &space) && movable(b, &space) && !names(i - 1, b) && !names(i, a);
        let ids = (
            a[key::ID].as_str()?.to_owned(),
            b[key::ID].as_str()?.to_owned(),
        );
        free.then_some((i - 1, ids.0, ids.1))
    })
}

/// The scene with the root layers at `first` and the one after it traded.
pub fn reorder_at(scene: &Value, first: usize) -> Option<Other> {
    let mut out = scene.clone();
    let layers = out[key::LAYERS].as_array_mut()?;
    (first + 1 < layers.len()).then(|| layers.swap(first, first + 1))?;
    Some(Other {
        scene: out,
        view: View::Same,
    })
}

/// An edit of the first root layer's first written number of the layer
/// registry, halved, or of its `opacity` set when it writes none, with
/// the edit that writes the old value back, or takes the key out again.
pub fn edit_lines(scene: &Value) -> Option<(String, String)> {
    let layer = roots(scene).first()?;
    let id = layer[key::ID].as_str()?;
    let written = LAYER
        .rows
        .iter()
        .find_map(|spec| Some((spec.name, layer.get(spec.name)?.as_f64()?)));
    Some(match written {
        Some((name, value)) => {
            let half = crate::generate::values::json(value / 2.0);
            (
                format!("{id} {name}={half}"),
                format!("{id} {name}={}", layer[name]),
            )
        }
        None => (format!("{id} opacity=0.5"), format!("{id} opacity=none")),
    })
}

#[cfg(test)]
#[path = "../../tests/unit/relation/transform.rs"]
mod tests;
