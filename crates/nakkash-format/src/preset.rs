//! Entrance presets as data: named start values for properties. The built-ins
//! are in `presets.json`; a scene's `presets` key adds or overrides them.

use std::collections::HashSet;
use std::sync::OnceLock;

use serde_json::{Map, Value as Json};

use crate::anim::{AnimKey, AnimTrack, Easing, KeyValue};
use crate::doc::{AnimDoc, PresetsDoc};
use crate::fmt_num;
use crate::item::{ANIMATOR, ANIMATORS, Item, SELECTORS, props};
use crate::property::{Rest, Target};
use crate::shorthand::Behaviour;
use crate::table;
use crate::units::Time;
use crate::validate;
use crate::value::Value;

const BUILTIN_JSON: &str = include_str!("presets.json");

/// The starts JSON writes as strings.
const DISTANCES: [(&str, Start); 6] = [
    ("+d", Start::Plus),
    ("-d", Start::Minus),
    ("+h", Start::Height(1.0)),
    ("-h", Start::Height(-1.0)),
    ("+w", Start::Width(1.0)),
    ("-w", Start::Width(-1.0)),
];

/// Where a property starts when an entrance begins.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Start {
    /// An absolute value.
    Value(f64),
    /// The resting value plus the behaviour's distance; JSON `"+d"`.
    Plus,
    /// The resting value minus the behaviour's distance; JSON `"-d"`.
    Minus,
    /// The resting value plus this many times the height of the canvas the
    /// layer sits on; JSON `"+h"` and `"-h"`.
    Height(f64),
    /// The same with its width; JSON `"+w"` and `"-w"`.
    Width(f64),
}

impl Start {
    /// The start `"+d"` or `"-d"` stands for.
    pub(crate) fn distance(text: &str) -> Option<Start> {
        table::lookup(&DISTANCES, text).map(|(_, start)| *start)
    }

    /// Whether it is the resting value moved, rather than a value of its own.
    pub fn is_relative(self) -> bool {
        !matches!(self, Start::Value(_))
    }

    /// The accepted forms of a start: `a number, "+d", "-d", …`.
    pub(crate) fn form() -> &'static str {
        static FORM: OnceLock<String> = OnceLock::new();
        FORM.get_or_init(|| {
            let written: Vec<String> = table::names(&DISTANCES)
                .map(|name| format!("\"{name}\""))
                .collect();
            let (last, rest) = written.split_last().expect("there are named starts");
            format!("a number, {} or {last}", rest.join(", "))
        })
    }

    /// Where an exit with this start ends: a start relative to the rest moves
    /// the other way, so a layer leaves the way its entrance arrives, and an
    /// absolute one is kept.
    pub fn mirrored(self) -> Start {
        match self {
            Start::Value(_) => self,
            Start::Plus => Start::Minus,
            Start::Minus => Start::Plus,
            Start::Height(times) => Start::Height(-times),
            Start::Width(times) => Start::Width(-times),
        }
    }

    /// The start value of a target resting at `rest`, for a behaviour that
    /// travels `distance` pixels, on a canvas of `canvas` (width, height). A
    /// number starts every component of a point; validation allows that only
    /// where the property broadcasts.
    pub fn resolve(self, rest: &Value, distance: f64, canvas: (f64, f64)) -> Value {
        let offset = |d: f64| Value::Number(rest.components()[0] + d);
        match self {
            Start::Value(v) => Value::splat(rest.value_type(), v),
            Start::Plus => offset(distance),
            Start::Minus => offset(-distance),
            Start::Height(times) => offset(times * canvas.1),
            Start::Width(times) => offset(times * canvas.0),
        }
    }
}

/// A preset: the properties or components it animates and where each starts.
#[derive(Debug, Clone, PartialEq)]
pub struct PresetSpec {
    /// Each target and its start, in the order written.
    pub props: Vec<(Target, Start)>,
}

/// The built-in presets in file order, parsed once.
///
/// # Panics
/// If `presets.json` is invalid, which a unit test rules out.
pub fn builtin_presets() -> &'static [(String, PresetSpec)] {
    static BUILTIN: OnceLock<Vec<(String, PresetSpec)>> = OnceLock::new();
    BUILTIN.get_or_init(|| {
        let doc: PresetsDoc =
            serde_json::from_str(BUILTIN_JSON).expect("presets.json holds preset objects");
        validate::presets(&doc).expect("presets.json holds valid presets")
    })
}

/// A layer's entrance written as an `anim` object in JSON text, one string
/// track per property of `spec`, as the compiler builds it from `in`.
///
/// `rest` gives each target's resting value on the layer, or `None` when it
/// is not known yet; then there is no expansion. `others`, the layer's tracks
/// as written, are appended unless the preset animates them, so the result
/// can replace the whole `anim`.
pub(crate) fn expand_as_anim(
    spec: &PresetSpec,
    behaviour: &Behaviour,
    rest: impl Fn(Target) -> Option<Value>,
    (fps, canvas): (f64, (f64, f64)),
    others: &AnimDoc,
) -> Option<String> {
    let (start, end) = behaviour.frames(fps);
    let mut tracks: Map<String, Json> = spec
        .props
        .iter()
        .map(|&(target, from)| {
            let rest = rest(target)?;
            let from = from.resolve(&rest, behaviour.distance, canvas);
            let track = format!(
                "{from} -> {rest} @{}-{}f {}",
                fmt_num(start),
                fmt_num(end),
                behaviour.curve
            );
            Some((target.name().to_owned(), Json::String(track)))
        })
        .collect::<Option<_>>()?;
    for (name, track) in others {
        tracks.entry(name.as_str()).or_insert_with(|| {
            // A track holds only strings and finite numbers, which always convert.
            serde_json::to_value(track).expect("a track converts to JSON")
        });
    }
    Some(Json::Object(tracks).to_string())
}

/// The text animator an entrance on the parts of a text makes, ahead of the
/// layer's own: it moves each part from the preset's start to rest over the
/// behaviour's frames with its curve, a `range` selector by the same parts
/// chooses every part, and the parts take turns by the behaviour's stagger
/// and order; starts measured in the canvas's size read `canvas`, its width
/// and height. `None` when the behaviour moves the whole layer.
///
/// # Panics
/// If the preset moves a property a text animator does not have, which
/// validation rules out.
pub fn parts_animator(
    spec: &PresetSpec,
    behaviour: &Behaviour,
    fps: f64,
    canvas: (f64, f64),
) -> Option<Item> {
    let parts = behaviour.parts?;
    let choice = |choices: &[&str], name: &str| {
        choices
            .iter()
            .position(|c| *c == name)
            .expect("a choice of the setting")
    };
    let (start, end) = behaviour.frames(fps);
    let anim = spec
        .props
        .iter()
        .map(|&(target, from)| {
            let prop = ANIMATOR
                .props()
                .find(|p| p.name() == target.prop.name())
                .expect("validation allows only properties a text animator has");
            let target = Target {
                prop,
                component: target.component,
            };
            let Rest::Value(whole) = &prop.spec().rest else {
                unreachable!("an animator property rests at a value")
            };
            let rest = target.rest_of(whole.clone());
            AnimTrack {
                target,
                keys: vec![
                    AnimKey {
                        time: Time::Frames(start),
                        value: KeyValue::Set(from.resolve(&rest, behaviour.distance, canvas)),
                        easing: Easing::All(behaviour.curve),
                        path: None,
                    },
                    AnimKey {
                        time: Time::Frames(end),
                        value: KeyValue::Set(rest),
                        easing: Easing::All(crate::Curve::Linear),
                        path: None,
                    },
                ],
                listen: None,
                repeat: None,
            }
        })
        .collect();
    let selector = Item {
        kind: &SELECTORS[0],
        id: None,
        values: Vec::new(),
        settings: SELECTORS[0]
            .settings
            .iter()
            .map(|s| match s.name {
                "by" => choice(s.choices, parts),
                _ => choice(s.choices, s.default),
            })
            .collect(),
        items: Vec::new(),
        anim: Vec::new(),
        hidden: false,
        input: None,
        outline: None,
        pivots: None,
    };
    Some(Item {
        kind: &ANIMATORS[0],
        id: None,
        values: vec![(
            props::ANIMATOR_STAGGER,
            Value::Number(behaviour.stagger.to_frames(fps)),
        )],
        settings: ANIMATORS[0]
            .settings
            .iter()
            .map(|s| match s.name {
                "by" => choice(s.choices, parts),
                "order" => choice(s.choices, behaviour.order),
                _ => choice(s.choices, s.default),
            })
            .collect(),
        items: vec![selector],
        anim,
        hidden: false,
        input: None,
        outline: None,
        pivots: None,
    })
}

/// Finds `name` among a scene's own presets first, then the built-ins.
pub(crate) fn lookup<'a>(own: &'a [(String, PresetSpec)], name: &str) -> Option<&'a PresetSpec> {
    table::lookup(own.iter().chain(builtin_presets()), name).map(|(_, spec)| spec)
}

/// The usable preset names, a scene's own first, without duplicates.
pub(crate) fn names(own: &[(String, PresetSpec)]) -> Vec<&str> {
    let mut seen = HashSet::new();
    table::names(own.iter().chain(builtin_presets()))
        .filter(|name| seen.insert(*name))
        .collect()
}

#[cfg(test)]
#[path = "../tests/unit/preset.rs"]
mod tests;
