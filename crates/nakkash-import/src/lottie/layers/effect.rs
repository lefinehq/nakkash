//! Effects: those the player draws by the match names they were exported
//! from, each parameter by its place, and the controls that expressions
//! read. The others are noted.

use super::stream::{color, number, point, stream};
use super::{Lowering, Stage, note};
use crate::lottie::model::{Effect, EffectValue, Layer, Property as Kept};
use crate::map::SHADOW_SNAP;
use crate::model::{Child, Group, Property, Stream, Value};

/// What a shadow's softness is multiplied by: the player's Gaussian has a
/// standard deviation of 0.25 of it, the shadow a project maps to 0.21.
const SOFTNESS: f64 = 0.25 / 0.21;

/// What kind of value a parameter has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum As {
    Number,
    Color,
    /// How soft a shadow is, in quarters of a standard deviation.
    Softness,
    /// A layer, by the number others name it by.
    Layer,
    /// A mask, by its place from 1.
    Mask,
    /// One the player does not read.
    Unread,
}

/// An effect the player draws.
struct Kind {
    /// Its code.
    code: i64,
    /// Its match name, which starts those of its parameters.
    to: &'static str,
    /// Its parameters in the order of the file: the number of each and what
    /// it is.
    values: &'static [(u8, As)],
    /// What it does that no parameter of the file says.
    also: &'static [(&'static str, f64)],
}

/// Every effect the player draws that the scene draws too.
static KINDS: &[Kind] = &[
    Kind {
        code: 20,
        also: &[],
        to: "ADBE Tint",
        values: &[(1, As::Color), (2, As::Color), (3, As::Number)],
    },
    Kind {
        code: 21,
        also: &[],
        to: "ADBE Fill",
        // The player fills the whole layer, whatever mask and feather the
        // file names.
        values: &[
            (0, As::Unread),
            (0, As::Unread),
            (2, As::Color),
            (0, As::Unread),
            (0, As::Unread),
            (0, As::Unread),
            (5, As::Number),
        ],
    },
    Kind {
        code: 22,
        // The player's brush has a hard edge, whatever the file says.
        also: &[("ADBE Stroke-0004", 1.0)],
        to: "ADBE Stroke",
        values: &[
            (1, As::Mask),
            (10, As::Number),
            (11, As::Number),
            (2, As::Color),
            (3, As::Number),
            (4, As::Unread),
            (5, As::Number),
            (8, As::Number),
            (9, As::Number),
            (6, As::Number),
            (7, As::Number),
        ],
    },
    Kind {
        code: 23,
        also: &[],
        to: "ADBE Tritone",
        values: &[
            (1, As::Color),
            (2, As::Color),
            (3, As::Color),
            (4, As::Number),
        ],
    },
    Kind {
        code: 25,
        also: &[(SHADOW_SNAP, 0.0)],
        to: "ADBE Drop Shadow",
        values: &[
            (1, As::Color),
            (2, As::Number),
            (3, As::Number),
            (4, As::Number),
            (5, As::Softness),
            (6, As::Number),
        ],
    },
    Kind {
        code: 28,
        also: &[],
        to: "ADBE Set Matte3",
        values: &[
            (1, As::Layer),
            (2, As::Number),
            (3, As::Number),
            (4, As::Number),
            (5, As::Number),
            (6, As::Number),
        ],
    },
    Kind {
        code: 29,
        also: &[("LightBlur-Space", 1.0)],
        to: "LightBlur",
        values: &[(1, As::Number), (2, As::Number), (3, As::Number)],
    },
];

/// The code of a levels effect, whose parameters keep the number their
/// match name ends with.
const LEVELS: i64 = 24;
/// Effects the player draws and the scene does not take from it.
const DRAWN: [i64; 2] = [LEVELS, 35];

impl Lowering<'_> {
    /// The effects of `layer`, on its `stage`.
    pub(super) fn effects(&mut self, layer: &Layer, stage: &Stage<'_>, at: &str) -> Vec<Child> {
        let mut made = Vec::new();
        for effect in &layer.effects {
            let at = format!("{at}/{}", effect.name);
            let kind = KINDS.iter().find(|kind| kind.code == effect.code);
            let named = effect.match_name.as_deref().unwrap_or_default();
            let children = match kind {
                Some(kind) => kind
                    .values
                    .iter()
                    .zip(&effect.values)
                    .filter_map(|((number, what), value)| {
                        let name = format!("{}-{number:04}", kind.to);
                        self.parameter(&name, *what, value, stage, &at)
                    })
                    .chain(kind.also.iter().map(|&(name, value)| {
                        Property::new(name, Stream::Static(Value::Number(value))).into()
                    }))
                    .collect(),
                None if is_control(named) => self.controls(effect, stage, &at),
                None => {
                    if effect.enabled {
                        let what = match DRAWN.contains(&effect.code) {
                            true => "an effect (left out)",
                            false => "an effect the player does not draw (left out)",
                        };
                        let what = format!("`{named}`: {what}");
                        note(&mut self.notes, self.item, &at, &what);
                    }
                    continue;
                }
            };
            let mut group = Group::new(kind.map_or(named, |kind| kind.to), children);
            group.name = Some(effect.name.clone());
            group.enabled = effect.enabled;
            made.push(group.into());
        }
        made
    }

    /// The parameters of the control `effect`, by the names it was exported
    /// with.
    fn controls(&mut self, effect: &Effect, stage: &Stage<'_>, at: &str) -> Vec<Child> {
        effect
            .values
            .iter()
            .filter_map(|value| {
                let name = value.match_name.as_deref()?;
                let kept = value.value.as_ref()?;
                // The codes of a colour and of a point.
                let made = match value.code {
                    2 => stream(kept, stage.clock, color, None),
                    3 => stream(kept, stage.clock, point([1.0; 2]), None),
                    _ => stream(kept, stage.clock, number(1.0), None),
                };
                let mut made = self.finished(name, made, kept, at);
                made.name = Some(value.name.clone());
                Some(made.into())
            })
            .collect()
    }

    /// The parameter `value` as the property `name`.
    fn parameter(
        &mut self,
        name: &str,
        what: As,
        value: &EffectValue,
        stage: &Stage<'_>,
        at: &str,
    ) -> Option<Child> {
        let kept: &Kept = value.value.as_ref()?;
        let first = || super::still_of(kept, 0.0).round() as i64;
        let still = |value: Value| Stream::Static(value);
        let made = match what {
            As::Number => stream(kept, stage.clock, number(1.0), None),
            As::Softness => stream(kept, stage.clock, number(SOFTNESS), None),
            As::Color => stream(kept, stage.clock, color, None),
            As::Unread => return None,
            As::Layer => still(Value::Layer(*stage.by_index.get(&first())?)),
            As::Mask => match u32::try_from(first()) {
                Ok(mask) if mask > 0 => still(Value::Mask(mask)),
                _ => return None,
            },
        };
        let mut made = self.finished(name, made, kept, at);
        // A slot's own name stays; else it is the one expressions use.
        made.name = made.name.or_else(|| Some(value.name.clone()));
        Some(Child::Property(Property { ..made }))
    }
}

/// Whether the effect called `name` is a control, which draws nothing and
/// which expressions read.
fn is_control(name: &str) -> bool {
    name.starts_with("Pseudo/") || (name.starts_with("ADBE ") && name.ends_with(" Control"))
}
