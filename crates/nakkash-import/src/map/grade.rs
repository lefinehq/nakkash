//! A colour panel's effect (`ADBE Lumetri`), which holds a whole room of
//! controls in one: its basic correction and its vibrance become the
//! scene's `grade`, its curves of red, green and blue the scene's `curves`
//! ([D386]), its vignette the scene's `vignette` that follows the layer's
//! box ([D377]).
//!
//! What the scene does not draw, such as colour wheels and looks, is a part of its own here ([`PARTS`]), reported by what it is and only
//! where the project moves it off the value it rests at. So a project that
//! grades by the basic controls has nothing left to report.
//!
//! [D377]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D377-one-grading-effect-imports-as-the-items-it-draws.md
//! [D386]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D386-effects-within-masks-levels-and-curves-of-an-editing-project.md

use nakkash_format::item::EFFECTS;
use serde_json::{Map, Value as Json, json};

use super::Walk;
use super::curves::{self, Points};
use super::items::{Out, Place, Sink, insert, one_value};
use super::keys::{Convert, written};
use super::report::Fate;
use super::rows::{self, Kind, Missing, Row, To, row};
use crate::model::{Child, Group, Keyframe, Property, Stream, Value};

/// The effect's match name; its parameters' add a number of four digits.
pub(super) const EFFECT: &str = "ADBE Lumetri";

/// The controls that switch a whole section off.
mod section {
    pub(super) const BASIC: u32 = 3;
    pub(super) const CREATIVE: u32 = 23;
    pub(super) const CURVES: u32 = 37;
    pub(super) const WHEELS: u32 = 46;
    pub(super) const VIGNETTE: u32 = 50;
    pub(super) const KEY: u32 = 68;
}

const CREATIVE_SATURATION: u32 = 31;
const AMOUNT: u32 = 51;
const LEVEL_CURVES: u32 = 39;

/// What a control holds where it changes nothing.
#[derive(Debug, Clone, Copy)]
enum Rest {
    /// This number.
    At(f64),
    /// A menu's first choice, its "none".
    First,
    /// Data this reads as changing nothing.
    Data(fn(&[u8]) -> bool),
}

/// One number of the scene's, or several, that a control becomes: its
/// number, where the scene writes it, how, and where it rests.
type Control = (Row, f64);

/// The basic correction's controls.
const BASIC: [Control; 9] = [
    (percent("ADBE Lumetri-0007", "temperature"), 0.0),
    (percent("ADBE Lumetri-0008", "magenta"), 0.0),
    (
        row(
            "ADBE Lumetri-0011",
            To::Prop("exposure"),
            Convert::Number,
            Missing::Absent,
        ),
        0.0,
    ),
    (percent("ADBE Lumetri-0012", "contrast"), 0.0),
    (percent("ADBE Lumetri-0013", "highlights"), 0.0),
    (percent("ADBE Lumetri-0014", "shadows"), 0.0),
    (percent("ADBE Lumetri-0015", "whites"), 0.0),
    (percent("ADBE Lumetri-0016", "blacks"), 0.0),
    (percent("ADBE Lumetri-0020", "saturation"), 100.0),
];

/// The creative section's controls that a grade draws.
const CREATIVE: [Control; 2] = [
    (percent("ADBE Lumetri-0030", "vibrance"), 0.0),
    (percent("ADBE Lumetri-0031", "saturation"), 100.0),
];

/// The vignette's controls beside its amount, each at the scene's rest.
const VIGNETTE: [Control; 3] = [
    (percent("ADBE Lumetri-0052", "midpoint"), 50.0),
    (percent("ADBE Lumetri-0053", "roundness"), 0.0),
    (percent("ADBE Lumetri-0054", "feather"), 50.0),
];

/// A control in percent of the scene's `target`.
const fn percent(match_name: &'static str, target: &'static str) -> Row {
    row(
        match_name,
        To::Prop(target),
        Convert::Percent,
        Missing::Absent,
    )
}

/// A part of the effect the scene does not draw.
struct Part {
    /// The switch of the section it is in.
    section: u32,
    /// Its controls, by number. It changes something when any of them is
    /// off the value it rests at.
    controls: &'static [(u32, Rest)],
    /// A control that takes it back out at 0, such as a look's intensity.
    share: Option<u32>,
    /// What the report calls it.
    what: &'static str,
}

/// A part of `section`.
const fn part(section: u32, controls: &'static [(u32, Rest)], what: &'static str) -> Part {
    Part {
        section,
        controls,
        share: None,
        what,
    }
}

/// Every part the scene does not draw, in the effect's order.
const PARTS: [Part; 17] = [
    part(
        section::BASIC,
        &[
            (4, Rest::Data(is_no_path)),
            (5, Rest::First),
            (125, Rest::Data(is_no_path)),
            (127, Rest::First),
        ],
        "an input colour table (LUT)",
    ),
    part(
        section::BASIC,
        &[(98, Rest::Data(is_no_path)), (100, Rest::Data(is_no_path))],
        "a colour table (LUT) kept in its media",
    ),
    part(
        section::BASIC,
        &[(62, Rest::At(0.0))],
        "controls of high dynamic range",
    ),
    Part {
        section: section::CREATIVE,
        controls: &[
            (24, Rest::Data(is_no_path)),
            (25, Rest::First),
            (126, Rest::Data(is_no_path)),
            (128, Rest::First),
        ],
        share: Some(26),
        what: "a look, a colour table (LUT) by its number or file",
    },
    part(section::CREATIVE, &[(28, Rest::At(0.0))], "faded film"),
    part(
        section::CREATIVE,
        &[(29, Rest::At(0.0))],
        "sharpening in a colour effect",
    ),
    part(
        section::CREATIVE,
        &[(32, Rest::Data(is_untinted))],
        "a tint of the shadows and the highlights apart",
    ),
    part(
        section::CURVES,
        &[(LEVEL_CURVES, Rest::Data(is_luma_straight))],
        "a curve of luma",
    ),
    part(
        section::CURVES,
        &[(LEVEL_CURVES, Rest::Data(are_read))],
        "curves of red, green or blue the import does not read",
    ),
    part(
        section::CURVES,
        &[(42, Rest::Data(are_flat))],
        "a curve of saturation by hue",
    ),
    part(
        section::CURVES,
        &[(106, Rest::Data(are_flat))],
        "a curve of hue by hue",
    ),
    part(
        section::CURVES,
        &[(108, Rest::Data(are_flat))],
        "a curve of luma by hue",
    ),
    part(
        section::CURVES,
        &[(110, Rest::Data(are_flat))],
        "a curve of saturation by luma",
    ),
    part(
        section::CURVES,
        &[(112, Rest::Data(are_flat))],
        "a curve of saturation by saturation",
    ),
    part(
        section::WHEELS,
        &[(47, Rest::Data(are_centred))],
        "colour wheels of shadows, midtones and highlights",
    ),
    part(
        section::KEY,
        &[
            // Its mask in place of the picture.
            (74, Rest::At(0.0)),
            (81, Rest::At(0.0)),
            (82, Rest::At(0.0)),
            (85, Rest::Data(are_centred)),
            (86, Rest::At(0.0)),
            (87, Rest::At(0.0)),
            (88, Rest::At(0.0)),
            (89, Rest::At(0.0)),
            (90, Rest::At(100.0)),
        ],
        "a correction of one range of colour, picked by hue, saturation and luma",
    ),
    part(
        section::BASIC,
        &[(60, Rest::Data(is_no_path))],
        "a layer of another grading app",
    ),
];

/// The most a parameter's number is that this table knows: headings,
/// switches and data the panel keeps for itself fill what is between the
/// controls above.
const LAST_KNOWN: u32 = 130;

/// The share of its levels a corner loses at each whole amount of the
/// vignette from -3 to 2, off the published fit of 16 renders on flat grey
/// (D377). An amount below 0 darkens, one above it brightens.
const CORNER: [(f64, f64); 6] = [
    (-3.0, 0.612),
    (-2.0, 0.444),
    (-1.0, 0.256),
    (0.0, 0.0),
    (1.0, -0.231),
    (2.0, -0.369),
];

/// The share of its levels a corner loses at `amount`, and how fast that
/// share changes there: between the amounts of [`CORNER`] on a line, past
/// them the share that is left changes by the factor of the last step.
fn corner(amount: f64) -> [f64; 2] {
    let at = CORNER
        .windows(2)
        .position(|pair| amount < pair[1].0)
        .unwrap_or(CORNER.len() - 2);
    let [(a, from), (b, to)] = [CORNER[at], CORNER[at + 1]];
    if (CORNER[0].0..=CORNER[CORNER.len() - 1].0).contains(&amount) {
        let slope = (to - from) / (b - a);
        return [from + slope * (amount - a), slope];
    }
    let rate = ((1.0 - to) / (1.0 - from)).ln() / (b - a);
    let left = (1.0 - from) * (rate * (amount - a)).exp();
    [1.0 - left, -left * rate]
}

/// `stream`, of the vignette's amounts, as the shares [`corner`] gives. A
/// key's speeds change as the share does at the key.
fn corners(stream: &Stream) -> Option<Stream> {
    let share = |value: &Value| match value {
        Value::Number(n) if n.is_finite() => Some(corner(*n)),
        _ => None,
    };
    Some(match stream {
        Stream::Static(value) => Stream::Static(Value::Number(share(value)?[0])),
        Stream::Animated(keys) => Stream::Animated(
            keys.iter()
                .map(|key| {
                    let [share, slope] = share(&key.value)?;
                    let mut key = Keyframe {
                        value: Value::Number(share),
                        ..key.clone()
                    };
                    for ease in key.in_ease.iter_mut().chain(&mut key.out_ease) {
                        ease.speed *= slope;
                    }
                    Some(key)
                })
                .collect::<Option<_>>()?,
        ),
    })
}

/// The value `property` holds all the time by its keys, if it does.
fn resting(property: &Property) -> Option<&Value> {
    match &property.value {
        Stream::Static(value) => Some(value),
        Stream::Animated(keys) => one_value(keys),
    }
}

/// The number `match_name`, one of the effect's parameters, ends in.
fn number(match_name: &str) -> Option<u32> {
    match_name
        .strip_prefix(EFFECT)?
        .strip_prefix('-')?
        .parse()
        .ok()
}

/// The numbers of `data`, 8 bytes each, or `None` unless there are `count`.
fn doubles(data: &[u8], count: usize) -> Option<Vec<f64>> {
    let (eights, rest) = data.as_chunks::<8>();
    (rest.is_empty() && eights.len() == count)
        .then(|| eights.iter().map(|b| f64::from_le_bytes(*b)).collect())
}

/// Whether `data`, a path as text, holds none: nothing, or only the mark
/// that ends it.
fn is_no_path(data: &[u8]) -> bool {
    data.len() <= 2 || data.iter().all(|byte| *byte == 0)
}

/// Whether `data`, the hue and the strength of the shadows' tint, then of
/// the highlights', tints nothing.
fn is_untinted(data: &[u8]) -> bool {
    doubles(data, 4).is_some_and(|n| n[1] == 0.0 && n[3] == 0.0)
}

/// Whether every wheel of `data`, each a hue, a luma and a strength, rests:
/// its luma in the middle, its strength 0.
fn are_centred(data: &[u8]) -> bool {
    doubles(data, data.len() / 8).is_some_and(|n| {
        let (wheels, rest) = n.as_chunks::<3>();
        !wheels.is_empty()
            && rest.is_empty()
            && wheels
                .iter()
                .all(|[_, luma, strength]| *luma == 0.5 && *strength == 0.0)
    })
}

/// The bytes one curve takes: what it is, how many points it has, then 32
/// points.
const CURVE: usize = 8 + 32 * 16;

/// Whether `holds` for every point of every curve of `data`.
fn every_point(data: &[u8], holds: impl Fn([f64; 2]) -> bool) -> bool {
    let (curves, rest) = data.as_chunks::<CURVE>();
    !curves.is_empty()
        && rest.is_empty()
        && curves.iter().all(|curve| {
            let count = u32::from_le_bytes([curve[4], curve[5], curve[6], curve[7]]) as usize;
            let (points, _) = curve[8..].as_chunks::<16>();
            count <= points.len()
                && points
                    .iter()
                    .take(count)
                    .all(|point| doubles(point, 2).is_some_and(|xy| holds([xy[0], xy[1]])))
        })
}

/// The curves of levels in `data`, of luma, red, green and blue in this
/// order, each by its points; `None` for data laid out otherwise.
fn levels(data: &[u8]) -> Option<[Points; 4]> {
    let (curves, rest) = data.as_chunks::<CURVE>();
    let curves: &[[u8; CURVE]; 4] = curves.try_into().ok().filter(|_| rest.is_empty())?;
    let points = |curve: &[u8; CURVE]| -> Option<Points> {
        let count = u32::from_le_bytes([curve[4], curve[5], curve[6], curve[7]]) as usize;
        let (points, _) = curve[8..].as_chunks::<16>();
        points
            .get(..count)?
            .iter()
            .map(|point| doubles(point, 2).map(|xy| [xy[0], xy[1]]))
            .collect()
    };
    let [luma, red, green, blue] = curves.each_ref().map(points);
    Some([luma?, red?, green?, blue?])
}

/// Whether every one of `points` is on the straight line.
#[expect(
    clippy::float_cmp,
    reason = "a point off the line by any amount bends it"
)]
fn is_straight(points: &[[f64; 2]]) -> bool {
    points.iter().all(|[x, y]| x == y)
}

/// Whether the curve of luma in `data` is straight. A bent one moves greys
/// as a curve of every channel would and leaves strong colours as they are,
/// which no curve of the scene does.
fn is_luma_straight(data: &[u8]) -> bool {
    levels(data).is_some_and(|[luma, ..]| is_straight(&luma))
}

/// Whether the scene draws the curves of red, green and blue in `data`.
fn are_read(data: &[u8]) -> bool {
    channels(data).is_some()
}

/// The curves of red, green and blue in `data`, no points for a straight
/// one; `None` where the scene does not draw one.
///
/// What a curve does past its first and its last point is not known. It is
/// one and the same where a curve ends at an edge of the levels: rising out
/// of black or into white it is cut there however it goes on.
fn channels(data: &[u8]) -> Option<[Points; 3]> {
    let [_, channels @ ..] = levels(data)?;
    let read = |points: Points| {
        if is_straight(&points) {
            return Some(Vec::new());
        }
        let within = points.iter().flatten().all(|c| (0.0..=1.0).contains(c));
        let in_order = points.windows(2).all(|pair| pair[0][0] < pair[1][0]);
        let [first, second, ..] = points[..] else {
            return None;
        };
        let [before, last] = [points[points.len() - 2], points[points.len() - 1]];
        let starts = first[0] <= 0.0 || first[1] <= 0.0 && second[1] > first[1];
        let ends = last[0] >= 1.0 || last[1] >= 1.0 && before[1] < last[1];
        (within && in_order && starts && ends && points.len() <= curves::MOST_POINTS)
            .then_some(points)
    };
    let [red, green, blue] = channels.map(read);
    Some([red?, green?, blue?])
}

/// Whether every curve of changes in `data` changes nothing.
fn are_flat(data: &[u8]) -> bool {
    every_point(data, |[_, y]| y == 0.0)
}

/// The items one effect becomes: which scene kind, the rows its controls
/// are written through, and the settings it holds.
static GRADE: Kind = Kind {
    match_name: EFFECT,
    item: "grade",
    table: &EFFECTS,
    rows: &[],
    parts: &[],
    switch: None,
};

/// As [`GRADE`], its curves.
static CURVED: Kind = Kind {
    match_name: EFFECT,
    item: "curves",
    table: &EFFECTS,
    rows: &[],
    parts: &[],
    switch: None,
};

/// As [`GRADE`], its vignette.
static FRAMED: Kind = Kind {
    match_name: EFFECT,
    item: "vignette",
    table: &EFFECTS,
    rows: &[],
    parts: &[],
    switch: None,
};

impl Walk<'_> {
    /// The items `group`, an [`EFFECT`], draws: its basic correction and
    /// its creative section as one `grade`, or two where the creative
    /// section changes saturation too, then its curves, then its vignette. A
    /// part that rests becomes no item.
    pub(super) fn colour_panel(&mut self, group: &Group, place: &Place<'_>) -> Vec<Json> {
        self.mapping.count(EFFECT, Fate::Mapped);
        let of = |id: u32| {
            group
                .properties()
                .find(|p| number(&p.match_name) == Some(id))
        };
        let on = |walk: &Self, id: u32| of(id).is_none_or(|p| walk.is_off(p, Rest::At(0.0)));
        self.parts(group, place, &on, &of);
        let moved = |walk: &Self, id: u32, controls: &'static [Control]| {
            controls
                .iter()
                .filter(|_| on(walk, id))
                .filter_map(|(row, rest)| {
                    let property = group
                        .properties()
                        .find(|p| p.match_name == row.match_name)?;
                    walk.is_off(property, Rest::At(*rest))
                        .then_some((row, property))
                })
                .collect::<Vec<_>>()
        };
        let mut grades = vec![moved(self, section::BASIC, &BASIC)];
        let creative = moved(self, section::CREATIVE, &CREATIVE);
        match creative
            .iter()
            .any(|(_, p)| number(&p.match_name) == Some(CREATIVE_SATURATION))
        {
            true => grades.push(creative),
            false => grades[0].extend(creative),
        }
        let mut items: Vec<(&Kind, Out)> = Vec::new();
        for controls in grades.into_iter().filter(|controls| !controls.is_empty()) {
            let mut out = Out::default();
            self.controls(&controls, &GRADE, &mut out, place);
            items.push((&GRADE, out));
        }
        let bent = of(LEVEL_CURVES)
            .filter(|_| on(self, section::CURVES))
            .and_then(resting)
            .and_then(|value| match value {
                Value::Data(data) => channels(data),
                _ => None,
            })
            .filter(|channels| channels.iter().any(|points| !points.is_empty()));
        if let Some(channels) = bent {
            let mut out = Out::default();
            let every: Points = Vec::new();
            for (name, points) in curves::NAMES
                .iter()
                .zip([&every].into_iter().chain(&channels))
            {
                if *name == curves::NAMES[0] || !points.is_empty() {
                    out.keys.insert((*name).into(), json!(curves::path(points)));
                }
            }
            items.push((&CURVED, out));
        }
        let amount =
            of(AMOUNT).filter(|p| on(self, section::VIGNETTE) && self.is_off(p, Rest::At(0.0)));
        if let Some(amount) = amount {
            let mut out = Out::default();
            out.keys.insert("falloff".into(), json!("frame"));
            if self.amount(amount, &mut out, place) {
                let shape = moved(self, section::VIGNETTE, &VIGNETTE);
                self.controls(&shape, &FRAMED, &mut out, place);
                items.push((&FRAMED, out));
            }
        }
        self.over(group, &mut items, place);
        items
            .into_iter()
            .map(|(kind, mut out)| {
                let primary = kind.scene_kind().primary_name().unwrap_or(kind.item);
                let value = out.keys.remove(primary).unwrap_or(json!(0));
                out.marks.rename(primary, kind.item);
                let mut keys = Map::new();
                keys.insert(kind.item.into(), value);
                keys.extend(out.finish());
                if !group.enabled {
                    keys.insert("hidden".into(), json!(true));
                }
                Json::Object(keys)
            })
            .collect()
    }

    /// Whether `property` is ever off `rest`. One that an expression moves
    /// is, unless it holds it there.
    fn is_off(&self, property: &Property, rest: Rest) -> bool {
        if property.hidden {
            return false;
        }
        if property.expression.as_ref().is_some_and(|e| e.enabled) {
            return match (rest, self.held(property)) {
                (Rest::At(at), Some(held)) => held != at,
                _ => true,
            };
        }
        !match (rest, resting(property)) {
            (Rest::At(at), Some(Value::Number(n))) => (n - at).abs() < 1e-6,
            (Rest::First, Some(Value::Number(n))) => *n <= 1.0,
            (Rest::Data(rests), Some(Value::Data(data))) => rests(data),
            _ => false,
        }
    }

    /// Reports every one of [`PARTS`] that changes something, and counts
    /// what the panel keeps for itself as ignored.
    fn parts<'g>(
        &mut self,
        group: &'g Group,
        place: &Place<'_>,
        on: &impl Fn(&Self, u32) -> bool,
        of: &impl Fn(u32) -> Option<&'g Property>,
    ) {
        for part in &PARTS {
            let drawn = on(self, part.section) && part.share.is_none_or(|id| on(self, id));
            let moved = part.controls.iter().find_map(|(id, rest)| {
                let property = of(*id)?;
                (drawn && self.is_off(property, *rest)).then_some(property)
            });
            if let Some(property) = moved {
                self.mapping.count(&property.match_name, Fate::Unsupported);
                let here = place.inside(&property.match_name);
                self.mapping.unsupported(&here.at, part.what);
            }
        }
        for child in &group.children {
            match child {
                Child::Property(property) => {
                    if number(&property.match_name).is_none_or(|id| id > LAST_KNOWN) {
                        self.unknown_property(property, &place.inside(&property.match_name));
                    }
                }
                Child::Group(child) if child.match_name == rows::EFFECT_BUILT_IN => {}
                Child::Group(child) => self.group(child, &place.inside(&child.match_name)),
            }
        }
    }

    /// Writes `controls` into `out`, an item of `kind`.
    fn controls(
        &mut self,
        controls: &[(&'static Row, &Property)],
        kind: &'static Kind,
        out: &mut Out,
        place: &Place<'_>,
    ) {
        let scene_kind = kind.scene_kind();
        let sink = Sink {
            registry: scene_kind.registry,
            kind: Some(scene_kind),
        };
        for (row, property) in controls {
            self.rows(&[property], std::slice::from_ref(*row), sink, out, place);
        }
    }

    /// Writes the vignette's `amount` into `out`; whether it could.
    fn amount(&mut self, amount: &Property, out: &mut Out, place: &Place<'_>) -> bool {
        let name = &amount.match_name;
        let here = place.inside(name);
        let stream = match amount.expression.as_ref().is_some_and(|e| e.enabled) {
            true => {
                let held = self.held(amount);
                if held.is_none() {
                    self.mapping.unsupported(
                        &here.at,
                        "an expression on a vignette's amount (its value is kept)",
                    );
                }
                held.map(|n| Stream::Static(Value::Number(n)))
            }
            false => None,
        };
        let scene_kind = FRAMED.scene_kind();
        let sink = Sink {
            registry: scene_kind.registry,
            kind: Some(scene_kind),
        };
        let shares = corners(stream.as_ref().unwrap_or(&amount.value))
            .and_then(|shares| written(&shares, Convert::Number, false, place.clock));
        let Some(shares) = shares else {
            self.mapping.count(name, Fate::Unsupported);
            self.mapping
                .unsupported(&here.at, "a vignette's amount the import does not read");
            return false;
        };
        insert(out, sink, "amount", None, shares, None);
        self.mapping.count(name, Fate::Mapped);
        true
    }

    /// Writes the effect's own opacity on its one item. Over several it
    /// would mix each alone, not what they draw together, so it is reported
    /// and left out.
    fn over(&mut self, group: &Group, items: &mut [(&Kind, Out)], place: &Place<'_>) {
        let built_in = group.children.iter().find_map(|child| match child {
            Child::Group(child) if child.match_name == rows::EFFECT_BUILT_IN => Some(child),
            _ => None,
        });
        let Some(built_in) = built_in else { return };
        let here = place.inside(rows::EFFECT_BUILT_IN);
        match items {
            [(_, out)] => self.effect_built_in(built_in, out, &here),
            _ => self.group(built_in, &here),
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/map/grade.rs"]
mod tests;
