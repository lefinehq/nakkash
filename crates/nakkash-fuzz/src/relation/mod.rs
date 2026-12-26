//! The metamorphic relations ([D103]): what must hold between a scene's
//! frames and the frames of a scene made from it, or of the same scene
//! drawn another way, with no reference to say what a frame should be.
//!
//! Each [`Relation`] is a row: its name, the [`Test`] that makes the other
//! side, the [`Rule`] the two must keep, and the reason the rule holds. A
//! rule is exact unless the arithmetic is known not to be, and a rule
//! weakened from exact names the operation that makes it inexact. A test
//! that cannot be made of a scene (no layer to blur, a blend across the
//! run to move) leaves the relation unresolved, never violated.
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and.md

pub mod calibrate;
pub mod transform;

use serde_json::Value;

use crate::compare::{Distance, View};

/// What a relation compares a scene with.
#[derive(Debug, Clone, Copy)]
pub enum Test {
    /// The scene's digests at each of these thread counts, each drawn in a
    /// process of its own.
    Threads(&'static [usize]),
    /// The case's frames drawn as two ranges by two processes, against all
    /// of them drawn by one.
    Split,
    /// The scene against another made from it, drawn in the same process
    /// and compared through a view.
    Pixels(fn(&Value) -> Option<Other>),
    /// The scene against itself drawn `fast` rather than `precise`.
    Fast,
    /// Two neighbours of the root list traded, once their drawings are seen
    /// to share no pixel on the case's frames.
    Reorder,
    /// An edit line of a layer's key and the line that writes the old value
    /// back: the file's text and frames are as they were.
    EditInverse,
    /// Each fix line the check prints, applied, leaves its layer with no
    /// finding of its rule.
    FixClears,
}

/// The other side of a [`Test::Pixels`]: a scene and how its frames line
/// up with the first's.
#[derive(Debug, Clone, PartialEq)]
pub struct Other {
    /// The scene.
    pub scene: Value,
    /// How its pixels line up.
    pub view: View,
}

/// How near two sides must be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rule {
    /// The same bits.
    Exact,
    /// No channel more than this many 8-bit levels apart.
    Level(u8),
    /// The mean channel difference and the share of channels more than
    /// `level` apart under these bounds; the largest is not bounded.
    Spread {
        /// The level a channel is counted past.
        level: u8,
        /// The most mean difference, in levels.
        mean: f64,
        /// The most share of channels past `level`.
        past: f64,
    },
}

impl Rule {
    /// The level channels are counted past when this rule is judged.
    pub fn level(self) -> u8 {
        match self {
            Rule::Exact => 0,
            Rule::Level(level) | Rule::Spread { level, .. } => level,
        }
    }

    /// Whether `distance` keeps the rule.
    pub fn keeps(self, distance: &Distance) -> bool {
        match self {
            Rule::Exact => distance.largest == 0,
            Rule::Level(level) => distance.largest <= level,
            Rule::Spread { mean, past, .. } => distance.mean <= mean && distance.past <= past,
        }
    }
}

/// One relation.
#[derive(Debug, Clone, Copy)]
pub struct Relation {
    /// Its name, as `relation NAME` and the case name it.
    pub name: &'static str,
    /// What the scene is compared with.
    pub test: Test,
    /// How near the two must be.
    pub rule: Rule,
    /// Why the rule holds.
    pub reason: &'static str,
}

/// The relations of D103 that are implemented, in its order. `vary-seed`
/// is not: it needs a variation spec, which a generated scene has none of.
pub const RELATIONS: [Relation; 14] = [
    Relation {
        name: "threads",
        test: Test::Threads(&[1, 2, 14]),
        rule: Rule::Exact,
        reason: "a frame is drawn the same on every thread count (D12, D75)",
    },
    Relation {
        name: "split",
        test: Test::Split,
        rule: Rule::Exact,
        reason: "a frame depends on its time, never on the frames drawn before it",
    },
    Relation {
        name: "rest-explicit",
        test: Test::Pixels(transform::rest_explicit),
        rule: Rule::Exact,
        reason: "a property written at its rest reads the same number as one left out",
    },
    Relation {
        name: "translate",
        test: Test::Pixels(transform::translate),
        rule: Rule::Level(1),
        reason: "moving every layer by whole px moves the frame; a moved coordinate may change \
                 the last bit of an edge's coverage, so one level",
    },
    Relation {
        name: "precomp",
        test: Test::Pixels(transform::precomp),
        rule: Rule::Level(1),
        reason: "layers drawn in a composition of the canvas's size and laid with no transform \
                 draw as they did; laying them first regroups a pixel's sums, so one level",
    },
    Relation {
        name: "reorder",
        test: Test::Reorder,
        rule: Rule::Level(1),
        reason: "two neighbours whose drawings share no pixel draw the same in either order; \
                 the ink a probe sees is 8-bit, so both may cover a pixel below one level, and \
                 their sums then regroup by up to one level (calibrated: 2 of 21 scenes)",
    },
    Relation {
        name: "edit-inverse",
        test: Test::EditInverse,
        rule: Rule::Exact,
        reason: "an edit and the edit that writes the old value back leave the file as it was",
    },
    Relation {
        name: "supersample",
        test: Test::Pixels(transform::supersample),
        rule: Rule::Spread {
            level: 32,
            mean: 0.5,
            past: 0.01,
        },
        reason: "a scene drawn at twice the size and averaged over 2 × 2 blocks is the scene; \
                 the two sample edges' coverage differently, so the mean and the share past a \
                 level are bounded, never the largest (calibrated: at most a mean of 0.2 and \
                 0.3 % past 32 levels); a scene that draws on the grid of px it runs on, by an \
                 effect of `transform::ON_THE_GRID`, a non-linear `channel-combiner`, dashes \
                 repeating within 2 px or an extrusion a point light shades, is left out, as \
                 twice the px draw it otherwise, and so is one whose root camera draws a 3D \
                 layer, whose depth twice the px do not double",
    },
    Relation {
        name: "remap-identity",
        test: Test::Pixels(transform::remap_identity),
        rule: Rule::Level(1),
        reason: "a remap that maps each time to itself shows the time shown without one; a \
                 scene with no composition is first laid through one, as `precomp`, which \
                 regroups a pixel's sums by up to one level",
    },
    Relation {
        name: "quality",
        test: Test::Fast,
        rule: Rule::Level(2),
        reason: "fast rounds to 8 and 16 bits where precise keeps floats, never further \
                 (measured on premultiplied channels so faint-alpha unpremultiplication does \
                 not amplify half a level by 255 / alpha); a scene with an effect of \
                 `transform::GAINS` set past its most is left out, as it multiplies that \
                 rounding too, and so is one whose lights shade a layer by more than \
                 `transform::MOST_LIGHT_GAIN`, or with an effect of `transform::CUTS`, which \
                 jumps where a level crosses a value, or with a `grade` steep near black, or with \
                 a `glass` whose slope, refraction or lighting amplifies a level past the rule; a \
                 layer a steep blend lays is drawn in floats at either quality (D274, D341, \
                 D309, D364, D375, D394)",
    },
    Relation {
        name: "still-blur",
        test: Test::Pixels(transform::still_blur),
        rule: Rule::Exact,
        reason: "motion blur of a layer that does not move over the shutter is the layer",
    },
    Relation {
        name: "override-inline",
        test: Test::Pixels(transform::override_inline),
        rule: Rule::Exact,
        reason: "an instance draws its composition read again with its slot values (D101)",
    },
    Relation {
        name: "fix-clears",
        test: Test::FixClears,
        rule: Rule::Exact,
        reason: "a fix line applies as printed and clears its finding (D102)",
    },
    Relation {
        name: "roundtrip",
        test: Test::Pixels(transform::roundtrip),
        rule: Rule::Exact,
        reason: "a scene written compact, split and flattened again is the same scene (D91)",
    },
];

/// The relation called `name`.
pub fn named(name: &str) -> Option<&'static Relation> {
    RELATIONS.iter().find(|relation| relation.name == name)
}

#[cfg(test)]
#[path = "../../tests/unit/relation/mod.rs"]
mod tests;
