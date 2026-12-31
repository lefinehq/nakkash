//! The lights of a canvas at one moment ([D159]): each light node that
//! shows, placed in its composition's space as a camera is, with its
//! colour, strength and reach then.
//!
//! [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md

use glam::{DMat4, DVec3};
use nakkash_format::Value;
use nakkash_format::light::{Falloff, LightKind};
use nakkash_format::property::Prop;

/// One light at one moment, in its composition's space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    /// Its kind, a row of [`LIGHT_KINDS`](nakkash_format::light::LIGHT_KINDS).
    pub kind: &'static LightKind,
    /// How it fades with distance, a row of
    /// [`FALLOFFS`](nakkash_format::light::FALLOFFS).
    pub falloff: &'static Falloff,
    /// Its colour, straight red, green and blue from 0 to 1.
    pub color: [f64; 3],
    /// How strong it is.
    pub intensity: f64,
    /// Where it is.
    pub position: DVec3,
    /// The way it shines, a unit vector: its own Z axis.
    pub direction: DVec3,
    /// The distance its falloff is measured against, in px.
    pub radius: f64,
    /// The whole angle of a spot light's cone, in degrees.
    pub cone: f64,
    /// How far inside its cone's edge a spot light fades in, in degrees.
    pub cone_feather: f64,
    /// How far past its cone's edge a spot light fades out, in degrees.
    pub cone_spill: f64,
    /// How much of its light its shadows take ([D488]); 0 for a light of a
    /// kind that casts none.
    ///
    /// [D488]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D488-a-spot-light-casts-shadows.md
    pub shadow: f64,
    /// How wide their soft edge is, as a share of how wide it shines.
    pub shadow_softness: f64,
    /// How far a surface is let off its own shadow, as such a share.
    pub shadow_bias: f64,
}

impl Light {
    /// The light of a node of kind `kind` and falloff `falloff` whose
    /// values are `values` and whose matrix to its composition's space is
    /// `world`.
    ///
    /// # Panics
    /// If `values` does not follow the registry's types.
    pub fn placed(
        kind: &'static LightKind,
        falloff: &'static Falloff,
        values: &[Value],
        world: DMat4,
    ) -> Light {
        let number = |prop: Prop| values[prop.index()].as_number().expect("a number property");
        let [r, g, b, _] = values[Prop::COLOR.index()]
            .as_color()
            .expect("a colour property");
        Light {
            kind,
            falloff,
            color: [r, g, b],
            intensity: number(Prop::INTENSITY),
            position: world.w_axis.truncate(),
            // A parent's scale may stretch the axis; a light whose axis is
            // squashed to nothing shines away from the viewer.
            direction: world.z_axis.truncate().try_normalize().unwrap_or(DVec3::Z),
            radius: number(Prop::RADIUS),
            cone: number(Prop::CONE),
            cone_feather: number(Prop::CONE_FEATHER),
            cone_spill: number(Prop::CONE_SPILL),
            shadow: number(Prop::SHADOW),
            shadow_softness: number(Prop::SHADOW_SOFTNESS),
            shadow_bias: number(Prop::SHADOW_BIAS),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/light.rs"]
mod tests;
