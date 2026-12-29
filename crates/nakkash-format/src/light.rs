//! Lights ([D159]): layers that draw nothing and shade the 3D layers of
//! their composition. What kinds of light there are, and what each takes,
//! is one row of [`LIGHT_KINDS`]; how a point or spot light fades with
//! distance is one row of [`FALLOFFS`]. The drawing side keeps a table of
//! the same rows, in the same order, with the functions that light a point
//! (`nakkash_raster::shade`); a test keeps the two in step.
//!
//! ```text
//! {"id":"key","light":"directional","color":"#FFF0D8","position":[400,-600],"z":-900,"target":[800,500]}
//! {"id":"fill","light":"ambient","color":"#4250C8","intensity":0.35}
//! {"id":"site","light":"point","falloff":"inverse-square","radius":600,"at":"820 460","z":80}
//! ```
//!
//! [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md

use std::fmt;

use crate::parse::key;
use crate::property::Prop;
use crate::table::{self, Named};

/// One kind of light.
pub struct LightKind {
    /// The name scenes write as the value of `light`.
    pub name: &'static str,
    /// The keys and rows only lights take that apply to this kind, besides
    /// `color` and `intensity`, which every light takes; with `target` and
    /// `target-z` when it aims.
    pub takes: &'static [&'static str],
    /// How it lights a point, for people and agents.
    pub doc: &'static str,
}

impl LightKind {
    /// Whether a light of this kind takes the key or row `name`.
    pub fn takes(&self, name: &str) -> bool {
        name == Prop::COLOR.name() || name == Prop::INTENSITY.name() || self.takes.contains(&name)
    }
}

impl fmt::Debug for LightKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

impl PartialEq for LightKind {
    fn eq(&self, other: &LightKind) -> bool {
        self.name == other.name
    }
}

impl Eq for LightKind {}

impl Named for LightKind {
    fn name(&self) -> &str {
        self.name
    }
}

/// The keys and rows a spot light takes beyond every light's.
const SPOT: [&str; 10] = [
    "radius",
    key::FALLOFF,
    "cone",
    "cone-feather",
    "cone-spill",
    "shadow",
    "shadow-softness",
    "shadow-bias",
    "target",
    "target-z",
];

/// Every kind of light, in the order the drawing side's table follows.
pub static LIGHT_KINDS: [LightKind; 4] = [
    LightKind {
        name: "ambient",
        takes: &[],
        doc: "light from no direction: every point of every lit layer takes it alike, by its \
              `ambient`",
    },
    LightKind {
        name: "directional",
        takes: &["target", "target-z"],
        doc: "parallel light along the light's own Z axis, as from the sun, with no falloff; \
              it turns to shine towards its `target` when it sets or animates one",
    },
    LightKind {
        name: "point",
        takes: &["radius", key::FALLOFF],
        doc: "light from the light's position every way, fading with distance by its `falloff`",
    },
    LightKind {
        name: "spot",
        takes: &SPOT,
        doc: "a point light within a cone of `cone` degrees about the light's Z axis, its edge \
              softened over `cone-feather` inside it and `cone-spill` past it; it turns to \
              shine towards its `target` when it sets or animates one, and casts shadows where \
              `shadow` is above 0",
    },
];

/// The kind of light called `name`, if there is one.
pub fn light_kind(name: &str) -> Option<&'static LightKind> {
    table::lookup(&LIGHT_KINDS, name)
}

/// The names of every kind of light, in order.
pub fn light_kind_names() -> impl Iterator<Item = &'static str> + Clone {
    LIGHT_KINDS.iter().map(|kind| kind.name)
}

/// One way a point or spot light fades with distance `d` from it, against
/// its `radius` `r`.
pub struct Falloff {
    /// The name scenes write as the value of `falloff`.
    pub name: &'static str,
    /// How it fades, for people and agents.
    pub doc: &'static str,
}

impl fmt::Debug for Falloff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

impl PartialEq for Falloff {
    fn eq(&self, other: &Falloff) -> bool {
        self.name == other.name
    }
}

impl Eq for Falloff {}

impl Named for Falloff {
    fn name(&self) -> &str {
        self.name
    }
}

/// Every falloff, in the order the drawing side's table follows; the
/// first, `none`, is a light's unless it says otherwise.
pub static FALLOFFS: [Falloff; 5] = [
    Falloff {
        name: "none",
        doc: "it does not fade: as strong at any distance",
    },
    Falloff {
        name: "smooth",
        doc: "it fades smoothly to nothing at `radius`: `(1 − (d/r)²)²` within it, 0 beyond",
    },
    Falloff {
        name: "inverse-square",
        doc: "it fades as light does, by the square of the distance, kept finite at the light: \
              `r² / (r² + d²)`, so half at `radius`",
    },
    Falloff {
        name: "inverse",
        doc: "it fades with the distance, whole at `radius` and stronger within it: `r / d`",
    },
    Falloff {
        name: "square-law",
        doc: "it fades with the square of the distance, whole at `radius` and stronger within \
              it: `(r / d)²`",
    },
];

/// The falloff called `name`, if there is one.
pub fn falloff(name: &str) -> Option<&'static Falloff> {
    table::lookup(&FALLOFFS, name)
}

/// The names of every falloff, in order.
pub fn falloff_names() -> impl Iterator<Item = &'static str> + Clone {
    FALLOFFS.iter().map(|falloff| falloff.name)
}

/// The keys and rows only lights take, the union of what every kind
/// takes beyond the aim a camera takes too: every row of [`Prop::LIGHT`],
/// then `falloff`.
pub fn light_only() -> impl Iterator<Item = &'static str> {
    Prop::LIGHT
        .into_iter()
        .map(Prop::name)
        .chain([key::FALLOFF])
}

#[cfg(test)]
#[path = "../tests/unit/light.rs"]
mod tests;
