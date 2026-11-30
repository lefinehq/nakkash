//! The scenes the relations compare a scene with, made from its JSON. Each
//! is a function of the scene alone, so a reduction tests the same
//! relation on every candidate, and returns none when the scene does not
//! meet the relation's precondition.
//!
//! Several move a run of the scene's root layers into a composition of the
//! canvas's size, rate and length, with no background, shown in their
//! place by one instance: the longest run in which no layer blends other
//! than normally, filters what is below it, is 3D, a camera or collapsed
//! (each reads what is below it in the root), and no parent, matte or
//! input crosses the run's edge.

use nakkash_format::compact::{Parts, compact};
use nakkash_format::include::{flatten, split};
use nakkash_format::property::{LAYER, Rest};
use nakkash_format::{Diagnostic, Document, Kind, key};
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

/// Whether the root layer `layer` may move into a composition: it reads
/// nothing below it in the root.
fn movable(layer: &Value) -> bool {
    let normal = layer[key::BLEND]
        .as_str()
        .is_none_or(|blend| blend == "normal");
    let flag = |key: &str| layer[key] == Value::Bool(true);
    normal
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
    let mut best: Option<std::ops::Range<usize>> = None;
    for start in 0..layers.len() {
        for end in start + 1..=layers.len() {
            let r = start..end;
            if !layers[r.clone()].iter().all(movable) {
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

/// Every root layer moved into a composition shown at twice its size on a
/// canvas twice the size.
pub fn supersample(scene: &Value) -> Option<Other> {
    let ((w, h), _, _) = space(scene)?;
    let mut doubled = precomp_with(scene, true, |shown| {
        shown.insert("scale".to_owned(), json!([2, 2]));
        shown.insert("position".to_owned(), json!([w, h]));
    })?;
    doubled[key::SIZE] = json!(format!("{}x{}", 2.0 * w, 2.0 * h));
    Some(Other {
        scene: doubled,
        view: View::Half,
    })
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
/// no composition, text animator or item track in it, nothing timed.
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
    let list = crate::pointer::Pointer::root().key(key::LAYERS);
    let names = |i: usize, other: &Value| {
        let id = other[key::ID].as_str().unwrap_or_default();
        crate::refs::layers_named(scene, &layers[i], &list.index(i))
            .iter()
            .any(|n| n == id)
    };
    (1..layers.len()).find_map(|i| {
        let (a, b) = (&layers[i - 1], &layers[i]);
        let free = movable(a) && movable(b) && !names(i - 1, b) && !names(i, a);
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
