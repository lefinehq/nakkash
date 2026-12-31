//! Shapes as the groups of a shape layer, by the table of codes.

use super::stream::{Clock, color, number, part, point, stream};
use super::{Lowering, note};
use crate::lottie::kinds::{self, As, Field};
use crate::lottie::model::{Property as Kept, Raw, Shape, Track};
use crate::map::BLOAT_CENTER;
use crate::model::{
    AlphaStop, Child, Color, ColorStop, Group, Path, Property, Stream, Value, Vertex,
};

/// The dashes and gaps a stroke takes, in turn.
const DASHES: [&str; 6] = [
    "ADBE Vector Stroke Dash 1",
    "ADBE Vector Stroke Gap 1",
    "ADBE Vector Stroke Dash 2",
    "ADBE Vector Stroke Gap 2",
    "ADBE Vector Stroke Dash 3",
    "ADBE Vector Stroke Gap 3",
];
/// The code of what is drawn backwards.
const REVERSED: f64 = 3.0;

impl Lowering<'_> {
    /// `shapes` as the children of a group.
    pub(super) fn shapes(&mut self, shapes: &[Shape], clock: Clock, at: &str) -> Vec<Child> {
        shapes
            .iter()
            .filter_map(|shape| self.shape(shape, clock, at))
            .map(Child::Group)
            .collect()
    }

    /// `shape` as a group; none for what draws nothing.
    fn shape(&mut self, shape: &Shape, clock: Clock, at: &str) -> Option<Group> {
        let at = format!("{at}/{}", shape.name.as_deref().unwrap_or(&shape.code));
        let mut made = match shape.code.as_str() {
            kinds::GROUP => self.group(shape, clock, &at),
            // It is part of the group around it.
            kinds::TRANSFORM => return None,
            kinds::MERGE => {
                if !shape.hidden {
                    note(
                        &mut self.notes,
                        self.item,
                        &at,
                        "merged paths (drawn apart, as the player draws them)",
                    );
                }
                return None;
            }
            "no" => return None,
            code => match kinds::kind(code) {
                Some(kind) => {
                    let children = self.item(shape, kind, clock, &at);
                    Group::new(kind.to, children)
                }
                None => {
                    let what = format!("a shape of the kind `{code}` (left out)");
                    note(&mut self.notes, self.item, &at, &what);
                    return None;
                }
            },
        };
        made.name.clone_from(&shape.name);
        // The player hides a path and a style, and applies the rest whether
        // it is switched off or not.
        let hides = matches!(
            shape.code.as_str(),
            "sh" | "rc" | "el" | "sr" | "fl" | "st" | "gf" | "gs"
        );
        made.enabled = !(shape.hidden && hides);
        Some(made)
    }

    /// A group of shapes, and the transform in it.
    fn group(&mut self, shape: &Shape, clock: Clock, at: &str) -> Group {
        let items = self.shapes(&shape.items, clock, at);
        let transform = shape
            .items
            .iter()
            .find(|item| item.code == kinds::TRANSFORM);
        let rows = match transform {
            Some(transform) => self.fields(kinds::GROUP_TRANSFORM, transform, clock, at),
            None => Vec::new(),
        };
        let mut items = Group::new("ADBE Vectors Group", items);
        let mut transform = Group::new("ADBE Vector Transform Group", rows);
        // Expressions name the two by these numbers.
        (items.number, transform.number) = (Some(2), Some(3));
        Group::new("ADBE Vector Group", vec![items.into(), transform.into()])
    }

    /// The properties of `shape`, of a `kind` the table has.
    fn item(
        &mut self,
        shape: &Shape,
        kind: &'static kinds::Kind,
        clock: Clock,
        at: &str,
    ) -> Vec<Child> {
        let mut children = self.fields(kind.fields, shape, clock, at);
        let choice = |key: &str| shape.settings.get(key).copied();
        let reversed = choice("d") == Some(REVERSED);
        let set = |children: &mut Vec<Child>, name: &str, value: f64| {
            children.retain(|child| !matches!(child, Child::Property(p) if p.match_name == name));
            children.push(Property::new(name, Stream::Static(Value::Number(value))).into());
        };
        match shape.code.as_str() {
            kinds::STAR => {
                let direction = if reversed { 3.0 } else { 1.0 };
                set(&mut children, kinds::DIRECTION, direction);
                round_as_the_player(shape, &mut children);
            }
            kinds::PATH => {
                set(&mut children, kinds::DIRECTION, 1.0);
                if reversed {
                    for child in &mut children {
                        if let Child::Property(property) = child {
                            backwards(&mut property.value);
                        }
                    }
                }
            }
            "rc" | "el" => set(
                &mut children,
                kinds::DIRECTION,
                if reversed { 3.0 } else { 1.0 },
            ),
            // What the player takes where the file does not say.
            "st" | "gs" => {
                for (key, name) in [
                    ("lc", "ADBE Vector Stroke Line Cap"),
                    ("lj", "ADBE Vector Stroke Line Join"),
                ] {
                    if choice(key).is_none_or(|code| code == 0.0) {
                        set(&mut children, name, 2.0);
                    }
                }
                self.dashes(shape, clock, at, &mut children);
            }
            kinds::REPEATER => {
                if let Some(step) = shape.items.first() {
                    let rows = self.fields(kinds::COPY_TRANSFORM, step, clock, at);
                    let rows = self.fades(shape, step, rows, at);
                    children.push(Group::new("ADBE Vector Repeater Transform", rows).into());
                }
            }
            // The player moves the points about their mean.
            "pb" => set(&mut children, BLOAT_CENTER, 1.0),
            "op" => set(&mut children, "ADBE Vector Offset Copies", 1.0),
            _ => {}
        }
        if let Some(stops) = shape.properties.get("g") {
            let count = choice("p").unwrap_or(0.0).clamp(0.0, 1_000.0) as usize;
            let stream = stream(stops, clock, |raw| gradient(raw, count), None);
            children.push(Property::new("ADBE Vector Grad Colors", stream).into());
        }
        children
    }

    /// The properties of `shape` that `fields` lists.
    fn fields(&mut self, fields: &[Field], shape: &Shape, clock: Clock, at: &str) -> Vec<Child> {
        let mut made = Vec::new();
        for field in fields {
            if field.kind == As::Choice {
                if let Some(code) = shape.settings.get(field.key) {
                    let value = Stream::Static(Value::Number(*code));
                    made.push(Property::new(field.to, value).into());
                }
                continue;
            }
            let Some(kept) = shape.properties.get(field.key) else {
                continue;
            };
            let value = match field.kind {
                As::Point => stream(kept, clock, point([1.0; 2]), Some([1.0; 3])),
                As::Color => stream(kept, clock, color, None),
                As::Path => stream(kept, clock, outline, None),
                As::Number | As::Choice => stream(kept, clock, number(1.0), None),
            };
            made.push(self.finished(field.to, value, kept, at).into());
        }
        made
    }

    /// The dashes of the stroke `shape`, among its `children`.
    fn dashes(&mut self, shape: &Shape, clock: Clock, at: &str, children: &mut Vec<Child>) {
        if shape.dashes.is_empty() {
            return;
        }
        if shape.dashes.len() > DASHES.len() {
            let what = format!(
                "a stroke of {} dashes and gaps (drawn with the first six)",
                shape.dashes.len()
            );
            note(&mut self.notes, self.item, at, &what);
        }
        let mut rows: Vec<Child> = Vec::new();
        for (length, name) in shape.dashes.iter().zip(DASHES) {
            let value = stream(length, clock, number(1.0), None);
            rows.push(self.finished(name, value, length, at).into());
        }
        if let Some(offset) = shape.properties.get("do") {
            let value = stream(offset, clock, number(1.0), None);
            rows.push(
                self.finished("ADBE Vector Stroke Offset", value, offset, at)
                    .into(),
            );
        }
        children.push(Group::new("ADBE Vector Stroke Dashes", rows).into());
    }

    /// The transform `rows` of a repeater with the opacity of its last copy
    /// moved out by one: the player's last copy has it, where the layered
    /// project's stops a step short.
    fn fades(&mut self, shape: &Shape, step: &Shape, rows: Vec<Child>, at: &str) -> Vec<Child> {
        let still = |kept: Option<&Kept>, missing: f64| match kept.map(|kept| &kept.value) {
            None => Some(missing),
            Some(Track::Still(raw)) => Some(part(raw, 0, missing)),
            Some(Track::Keys(_)) => None,
        };
        let (from, to) = (step.properties.get("so"), step.properties.get("eo"));
        let ends = (still(from, 100.0), still(to, 100.0));
        if let (Some(from), Some(to)) = ends
            && from == to
        {
            return rows;
        }
        let copies = still(shape.properties.get("c"), 0.0).map(f64::ceil);
        let (Some(copies), (Some(from), Some(to))) = (copies.filter(|n| *n > 1.0), ends) else {
            let what = "a repeater whose copies fade while their number or fade moves (its last \
                        copy a step short)";
            note(&mut self.notes, self.item, at, what);
            return rows;
        };
        let past = from + (to - from) * copies / (copies - 1.0);
        let mut rows = rows;
        for child in &mut rows {
            if let Child::Property(property) = child
                && property.match_name == "ADBE Vector Repeater Opacity 2"
            {
                property.value = Stream::Static(Value::Number(past));
            }
        }
        rows
    }
}

/// The path `raw` is.
pub(super) fn outline(raw: &Raw) -> Value {
    Value::Path(match raw {
        Raw::Path(path) => path.clone(),
        Raw::Numbers(_) => Path {
            closed: false,
            vertices: Vec::new(),
        },
    })
}

/// Scales the roundness of the star `shape`, among its `children`, so that a
/// scene's handles are as long as the player's: a quarter of the arc between
/// two points, where a scene takes a share of the way straight between them
/// ([D452]). A star whose points come and go keeps its roundness.
///
/// [D452]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D452-what-the-originals-own-frames-of-small-projects-settle.md
fn round_as_the_player(shape: &Shape, children: &mut [Child]) {
    let points = match shape.properties.get("pt").map(|kept| &kept.value) {
        Some(Track::Still(raw)) => part(raw, 0, 0.0).floor(),
        _ => return,
    };
    if points < 2.0 {
        return;
    }
    let half = std::f64::consts::PI / points;
    let share = half / 2.0 / (nakkash_scene::KAPPA * half.sin());
    for child in children {
        if let Child::Property(property) = child
            && property.match_name.ends_with("Roundess")
            && property.expression.is_none()
        {
            let scale = |value: &mut Value| {
                if let Value::Number(roundness) = value {
                    *roundness *= share;
                }
            };
            match &mut property.value {
                Stream::Static(value) => scale(value),
                Stream::Animated(keys) => keys.iter_mut().for_each(|key| scale(&mut key.value)),
            }
        }
    }
}

/// Turns every path of `stream` to run from its end.
fn backwards(stream: &mut Stream) {
    let turn = |value: &mut Value| {
        if let Value::Path(path) = value {
            path.vertices.reverse();
            for Vertex {
                in_tangent,
                out_tangent,
                ..
            } in &mut path.vertices
            {
                std::mem::swap(in_tangent, out_tangent);
            }
            // A closed one still starts where it did.
            if path.closed {
                path.vertices.rotate_right(1);
            }
        }
    };
    match stream {
        Stream::Static(value) => turn(value),
        Stream::Animated(keys) => keys.iter_mut().for_each(|key| turn(&mut key.value)),
    }
}

/// The stops of `raw`: `count` colours, each its place and three channels,
/// then alphas, each its place and value. The player sets a stop at a whole
/// percent of the way, so it stands there here.
fn gradient(raw: &Raw, count: usize) -> Value {
    let Raw::Numbers(numbers) = raw else {
        return Value::Gradient(Box::default());
    };
    // A file that does not say how many has only colours.
    let count = match count {
        0 => numbers.len() / 4,
        count => count,
    };
    let (colors, alphas) = numbers.split_at((count * 4).min(numbers.len()));
    let share = |n: f64| n.clamp(0.0, 1.0);
    // It rounds the single-precision number it keeps: 0.345 goes to 34 %.
    let place = |n: f64| (f64::from(share(n) as f32) * 100.0).round() / 100.0;
    let mut stops = crate::model::GradientStops::default();
    for stop in colors.as_chunks::<4>().0 {
        let [offset, r, g, b] = stop.map(share);
        stops.colors.push(ColorStop {
            offset: place(offset),
            midpoint: 0.5,
            color: [r, g, b, 1.0],
        });
    }
    for stop in alphas.as_chunks::<2>().0 {
        let [offset, alpha] = stop.map(share);
        stops.alphas.push(AlphaStop {
            offset: place(offset),
            midpoint: 0.5,
            alpha,
        });
    }
    Value::Gradient(Box::new(stops))
}

/// The colour `text` writes: `#rgb` or `#rrggbb`; black where it does not
/// read.
pub(super) fn web_color(text: &str) -> Color {
    let digits = text.trim().trim_start_matches('#');
    let digits: Option<Vec<u32>> = digits.chars().map(|c| c.to_digit(16)).collect();
    let [r, g, b] = match digits.as_deref() {
        Some(&[r, g, b]) => [r, g, b].map(|digit| digit * 17),
        Some(&[r, s, g, h, b, c, ..]) => [r * 16 + s, g * 16 + h, b * 16 + c],
        _ => [0; 3],
    }
    .map(|level| f64::from(level) / 255.0);
    Color { r, g, b, a: 1.0 }
}

#[cfg(test)]
#[path = "../../../tests/unit/lottie/layers/shape.rs"]
mod tests;
