//! Effects as the steps they run, for an accelerator to run the same ones
//! ([D74]).
//!
//! A plan is what an effect's parameters come to on one layer's pixels:
//! lengths already in pixels of the grid, choices already made. The CPU
//! functions of these effects run their own plan, so an accelerator that
//! runs a plan reads the parameters exactly as the reference does, and
//! never reads them itself. Plans are a table by effect name, [`PLANS`],
//! beside the registry rather than in it: an effect gains a plan by a row
//! here, and a row in the registry never has to change for it.
//!
//! [D74]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D074-an-opt-in-gpu-path-approximates-the-cpu-reference.md

use vello_cpu::kurbo::Vec2;

use crate::blur::{self, Edges, FindEdges, Sharpen, gaussian_radius};
use crate::channel::{self, SetMatte, ShiftChannels};
use crate::colour::{
    self, BlackWhite, BrightnessContrast, Curves, Exposure, Fill, HueSaturation, Invert, Levels,
    Tint, Tritone,
};
use crate::composite::{self, CompositeOriginal, Operation, SolidComposite};
use crate::cycle::{self, ColorCycle};
use crate::distort::{self, Distortion};
use crate::effect::{Effect, ParamValue, Space};
use crate::emboss::{self, Emboss};
use crate::extract::{self, Extract};
use crate::generate::{
    self, Beam, BlockDissolve, FourColor, FractalNoise, GridLines, IrisWipe, LinearWipe, Ramp,
    VenetianBlinds,
};
use crate::key::{self, ColorKey};
use crate::lens::{self, LensBlur};
use crate::light::{self, Bevel};
use crate::mosaic::{self, Mosaic};
use crate::noise::{self, Noise};
use crate::radial::{self, RadialBlur, RadialFastBlur};
use crate::roughen::{self, RoughenEdges};
use crate::vector::{self, VectorBlur};

/// The steps an effect runs on its layer's pixels. More variants come as
/// more effects gain plans, so a match on one needs a catch-all arm.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Plan {
    /// A blur: box passes along rows, then along columns.
    Blur(Blur),
    /// The bright parts blurred and combined with the layer.
    Glow(Glow),
    /// The layer's alpha, coloured, moved and blurred, behind the layer.
    Shadow(Shadow),
    /// The layer laid by an operation over a solid in its box.
    SolidComposite(SolidComposite),
    /// Each colour level through a curve's table.
    Curves(Box<Curves>),
    /// The layer's alpha from a level of a matte.
    SetMatte(SetMatte),
    /// Each colour channel's slope across its 3×3 pixels.
    FindEdges(FindEdges),
    /// Each colour's luma mapped between two colours.
    Tint(Tint),
    /// Each colour's luma picks a colour from shadows through midtones to
    /// highlights.
    Tritone(Tritone),
    /// The content recoloured with one colour, or the rest of its box.
    Fill(Fill),
    /// Each channel a level of the colour as it was.
    ShiftChannels(ShiftChannels),
    /// Each pixel moved away from the mean of its neighbours.
    Sharpen(Sharpen),
    /// Channels turned into 1 minus themselves.
    Invert(Invert),
    /// Levels mapped between two ranges through a gamma.
    Levels(Levels),
    /// Hues turned, saturation and lightness moved, or colourised.
    HueSaturation(HueSaturation),
    /// Light scaled, offset and raised to a gamma.
    Exposure(Exposure),
    /// Levels brightened or darkened and moved from or towards mid grey.
    BrightnessContrast(BrightnessContrast),
    /// Colours turned grey by their hues' shares, and tinted.
    BlackWhite(BlackWhite),
    /// A phase read off each pixel sent round a cycle of colours.
    ColorCycle(Box<ColorCycle>),
    /// Every pixel redrawn from a point of the layer the distortion moves
    /// it to.
    Distort(Distortion),
    /// A gradient between two colours.
    Ramp(Ramp),
    /// Four colours at four points, blended.
    FourColor(FourColor),
    /// A grid of lines, or its cells.
    Grid(GridLines),
    /// The layer hidden in stripes.
    VenetianBlinds(VenetianBlinds),
    /// The layer hidden block by block.
    BlockDissolve(BlockDissolve),
    /// The layer hidden behind a straight edge.
    LinearWipe(LinearWipe),
    /// A polygon hole in the layer.
    IrisWipe(IrisWipe),
    /// Fractal value noise.
    FractalNoise(FractalNoise),
    /// A straight beam along a line.
    Beam(Beam),
    /// The layer streaked along rays out from a point or rings round it.
    Radial(RadialBlur),
    /// The layer smeared along the slope of a map's level.
    Vector(VectorBlur),
    /// The layer spread over the shape of a lens's iris.
    Lens(LensBlur),
    /// The layer's alpha raised into a surface and lit from one side.
    Bevel(Bevel),
    /// The layer's box cut into blocks, each one colour.
    Mosaic(Mosaic),
    /// The layer kept where a level lies in a range.
    Extract(Extract),
    /// Colours near a key colour made transparent, or all else.
    ColorKey(ColorKey),
    /// Directional difference shading along a facing angle.
    Emboss(Emboss),
    /// Eroded or roughened alpha boundary with fractal noise.
    RoughenEdges(RoughenEdges),
    /// Per-pixel random colour noise.
    Noise(Noise),
    /// Pre-effect pixels composited back over the current pixels.
    CompositeOriginal(CompositeOriginal),
    /// Exponential radial blur along rays from a centre.
    RadialFastBlur(RadialFastBlur),
}

/// Passes of one extended box along one way of the grid: each averages
/// the `2⌊radius⌋ + 1` pixels around a pixel, and the two beyond them by
/// what `radius` has over `⌊radius⌋`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Passes {
    /// The box's radius, in pixels of the grid.
    pub radius: f32,
    /// How many times the box runs.
    pub count: usize,
}

impl Passes {
    /// No pass at all.
    pub const NONE: Passes = Passes {
        radius: 0.0,
        count: 0,
    };

    /// Whether running them changes anything.
    pub fn any(self) -> bool {
        self.count > 0 && self.radius > 0.0
    }
}

/// A blur made of box passes: along every row, then along every column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blur {
    /// The passes along each row.
    pub rows: Passes,
    /// The passes along each column, run after the rows'.
    pub columns: Passes,
    /// What lies beyond the grid's edges.
    pub edges: Edges,
}

impl Blur {
    /// Three passes each way that approach a Gaussian of standard
    /// deviation `sigma` px along rows and along columns; none along a way
    /// whose `sigma` is not above 0.
    pub fn gaussian(sigma: [f32; 2], edges: Edges) -> Blur {
        let passes = |sigma: f32| match sigma > 0.0 {
            true => Passes {
                radius: gaussian_radius(sigma),
                count: 3,
            },
            false => Passes::NONE,
        };
        Blur {
            rows: passes(sigma[0]),
            columns: passes(sigma[1]),
            edges,
        }
    }
}

/// The colours brighter than a threshold, or the parts more opaque than
/// it, blurred and combined with the layer by an operation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glow {
    /// What the light is taken from and the threshold tested against.
    pub based_on: GlowBase,
    /// The level, 0 to 1, below which a pixel gives no light: by
    /// [`GlowBase::ColorChannels`] each straight colour channel at or past
    /// it gives its own, and a pixel with any such channel keeps its alpha
    /// in the light; by [`GlowBase::Alpha`] a pixel whose alpha is at or
    /// past it gives the whole of itself.
    pub threshold: f32,
    /// How the light spreads, beyond the edges transparent.
    pub blur: Blur,
    /// What the spread light is multiplied by.
    pub intensity: f32,
    /// Where the layer goes against its light.
    pub composite: GlowComposite,
    /// How the light and the layer combine, when both are drawn.
    pub operation: Operation,
    /// The colours the light takes.
    pub colors: GlowColors,
}

/// What a [`Glow`]'s light is taken from ([D140]).
///
/// [D140]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D140-a-glow-may-be-based-on-alpha.md
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlowBase {
    /// The bright colour channels, each against the threshold ([D123]);
    /// a ramp is read at the light's luma.
    ///
    /// [D123]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D123-a-glow-holds-each-colour-channel-against-its-threshold.md
    ColorChannels,
    /// The pixels whose alpha is at or past the threshold, in their own
    /// colours; a ramp is read at the light's alpha, so an opaque layer
    /// lights by how far its spread alpha falls short of whole.
    Alpha,
}

/// The colours a [`Glow`]'s light takes ([D137]).
///
/// [D137]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D137-a-glow-may-light-in-its-own-a-and-b-colours.md
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GlowColors {
    /// Each lit channel its own colour, as the layer has it.
    Original,
    /// The colour a ramp between two colours gives at the light's level.
    Ramp(GlowRamp),
}

/// A ramp between colours `a` and `b` that a glow's light takes, read at
/// the light's level ([`GlowBase`]): the level times `loops`, plus
/// `phase`, runs through the ramp's loops, each one way from one colour
/// to the other and shaped by `looping`, and `midpoint` is where in a
/// loop the two colours mix half and half ([D140]).
///
/// [D140]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D140-a-glow-may-be-based-on-alpha.md
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlowRamp {
    /// Colour A, unpremultiplied red, green and blue.
    pub a: [f32; 3],
    /// Colour B, unpremultiplied red, green and blue.
    pub b: [f32; 3],
    /// The shape of each loop.
    pub looping: GlowLooping,
    /// How many loops the levels from 0 to 1 run through, each one way
    /// between A and B.
    pub loops: f32,
    /// Where the ramp begins, in loops.
    pub phase: f32,
    /// The point of a loop's way from A to B, 0 to 1, at which the two
    /// colours mix half and half; lower uses less of A.
    pub midpoint: f32,
}

/// How a [`GlowRamp`] runs through its loops ([D140]).
///
/// [D140]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D140-a-glow-may-be-based-on-alpha.md
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlowLooping {
    /// From A to B in the first loop, back to A in the second, and so on.
    TriangleFromA,
    /// From B to A in the first loop, back to B in the second, and so on.
    TriangleFromB,
    /// From A to B, then A again at once.
    SawtoothAToB,
    /// From B to A, then B again at once.
    SawtoothBToA,
}

impl GlowRamp {
    /// The colour the ramp gives at `level`, 0 to 1. A level that ends a
    /// sawtooth's loop exactly ends it: the last loop's end is not the next
    /// one's start. A triangle turns at the end of each loop, so it has
    /// no such jump.
    #[must_use]
    pub fn at(&self, level: f32) -> [f32; 3] {
        let along = level * self.loops + self.phase;
        let mut f = along - along.floor();
        if f == 0.0 && along > 0.0 {
            f = 1.0;
        }
        // Where a triangle is, 0 to 1: up in even loops, down in odd ones.
        let bounce = {
            let two = along.rem_euclid(2.0);
            if two > 1.0 { 2.0 - two } else { two }
        };
        // How far towards B, 0 to 1.
        let t = match self.looping {
            GlowLooping::SawtoothAToB => f,
            GlowLooping::SawtoothBToA => 1.0 - f,
            GlowLooping::TriangleFromA => bounce,
            GlowLooping::TriangleFromB => 1.0 - bounce,
        };
        let w = match self.midpoint {
            m if m <= 0.0 => f32::from(u8::from(t > 0.0)),
            m if m >= 1.0 => f32::from(u8::from(t >= 1.0)),
            // A power curve through (midpoint, 1/2).
            m => t.powf(0.5_f32.ln() / m.ln()),
        };
        [0, 1, 2].map(|c| self.a[c] + (self.b[c] - self.a[c]) * w)
    }
}

/// Where a [`Glow`] puts its layer against its light.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlowComposite {
    /// The light laid over the layer by the operation.
    WithOriginal,
    /// The light alone, in place of the layer.
    GlowOnly,
    /// The layer laid over the light by the operation.
    BehindOriginal,
}

/// The layer's alpha as a shadow behind it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shadow {
    /// The shadow's colour, unpremultiplied red, green and blue.
    pub color: [f32; 3],
    /// What the layer's alpha is multiplied by.
    pub opacity: f32,
    /// How far the shadow moves, in pixels of the grid.
    pub offset: Vec2,
    /// How the shadow softens.
    pub blur: Blur,
    /// Whether the shadow replaces the layer, rather than lying behind it.
    pub alone: bool,
}

/// A shadow cast inside the layer's outline: the layer's alpha moved and
/// blurred, and what it leaves uncovered inside the layer shaded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InnerShadow {
    /// The shadow's colour, unpremultiplied red, green and blue.
    pub color: [f32; 3],
    /// What the uncovered share is multiplied by.
    pub opacity: f32,
    /// How far the outline that casts the shadow moves, in pixels of the
    /// grid.
    pub offset: Vec2,
    /// How the moved outline softens.
    pub blur: Blur,
    /// How the shadow's colour lays on the layer's.
    pub operation: Operation,
}

/// One row of [`PLANS`]: an effect's name and how its parameter values on
/// a layer's pixels become its plan.
#[derive(Debug, Clone, Copy)]
pub struct PlanSpec {
    /// The effect's name in the registry.
    pub name: &'static str,
    /// Its plan from its values, in the order of its parameters, and the
    /// space of the pixels it runs on.
    pub plan: fn(&[ParamValue], &Space) -> Plan,
}

/// Every effect that has a plan.
pub const PLANS: &[PlanSpec] = &[
    PlanSpec {
        name: "gaussian-blur",
        plan: |values, space| Plan::Blur(blur::gaussian_blur_plan(values, space)),
    },
    PlanSpec {
        name: "box-blur",
        plan: |values, space| Plan::Blur(blur::box_blur_plan(values, space)),
    },
    PlanSpec {
        name: "glow",
        plan: |values, space| Plan::Glow(blur::glow_plan(values, space)),
    },
    PlanSpec {
        name: "drop-shadow",
        plan: |values, space| Plan::Shadow(blur::drop_shadow_plan(values, space)),
    },
    PlanSpec {
        name: "solid-composite",
        plan: |values, space| Plan::SolidComposite(composite::solid_composite_plan(values, space)),
    },
    PlanSpec {
        name: "curves",
        plan: |values, space| Plan::Curves(Box::new(colour::curves_plan(values, space))),
    },
    PlanSpec {
        name: "set-matte",
        plan: |values, space| Plan::SetMatte(channel::set_matte_plan(values, space)),
    },
    PlanSpec {
        name: "find-edges",
        plan: |values, space| Plan::FindEdges(blur::find_edges_plan(values, space)),
    },
    PlanSpec {
        name: "tint",
        plan: |values, space| Plan::Tint(colour::tint_plan(values, space)),
    },
    PlanSpec {
        name: "tritone",
        plan: |values, space| Plan::Tritone(colour::tritone_plan(values, space)),
    },
    PlanSpec {
        name: "fill",
        plan: |values, space| Plan::Fill(colour::fill_plan(values, space)),
    },
    PlanSpec {
        name: "shift-channels",
        plan: |values, space| Plan::ShiftChannels(channel::shift_channels_plan(values, space)),
    },
    PlanSpec {
        name: "sharpen",
        plan: |values, space| Plan::Sharpen(blur::sharpen_plan(values, space)),
    },
    PlanSpec {
        name: "invert",
        plan: |values, space| Plan::Invert(colour::invert_plan(values, space)),
    },
    PlanSpec {
        name: "levels",
        plan: |values, space| Plan::Levels(colour::levels_plan(values, space)),
    },
    PlanSpec {
        name: "hue-saturation",
        plan: |values, space| Plan::HueSaturation(colour::hue_saturation_plan(values, space)),
    },
    PlanSpec {
        name: "exposure",
        plan: |values, space| Plan::Exposure(colour::exposure_plan(values, space)),
    },
    PlanSpec {
        name: "brightness-contrast",
        plan: |values, space| {
            Plan::BrightnessContrast(colour::brightness_contrast_plan(values, space))
        },
    },
    PlanSpec {
        name: "extract",
        plan: |values, space| Plan::Extract(extract::extract_plan(values, space)),
    },
    PlanSpec {
        name: "mosaic",
        plan: |values, space| Plan::Mosaic(mosaic::mosaic_plan(values, space)),
    },
    PlanSpec {
        name: "color-key",
        plan: |values, space| Plan::ColorKey(key::color_key_plan(values, space)),
    },
    PlanSpec {
        name: "black-white",
        plan: |values, space| Plan::BlackWhite(colour::black_white_plan(values, space)),
    },
    PlanSpec {
        name: "color-cycle",
        plan: |values, space| Plan::ColorCycle(Box::new(cycle::color_cycle_plan(values, space))),
    },
    PlanSpec {
        name: "displacement-map",
        plan: |values, _| {
            Plan::Distort(Distortion::DisplacementMap(distort::displacement_map_plan(
                values,
            )))
        },
    },
    PlanSpec {
        name: "turbulent-displace",
        plan: |values, _| {
            Plan::Distort(Distortion::TurbulentDisplace(
                distort::turbulent_displace_plan(values),
            ))
        },
    },
    PlanSpec {
        name: "polar-coordinates",
        plan: |values, _| {
            Plan::Distort(Distortion::PolarCoordinates(
                distort::polar_coordinates_plan(values),
            ))
        },
    },
    PlanSpec {
        name: "lens-distortion",
        plan: |values, _| {
            Plan::Distort(Distortion::LensDistortion(distort::lens_distortion_plan(
                values,
            )))
        },
    },
    PlanSpec {
        name: "repeat-tile",
        plan: |values, _| Plan::Distort(Distortion::RepeatTile(distort::repeat_tile_plan(values))),
    },
    PlanSpec {
        name: "motion-tile",
        plan: |values, _| Plan::Distort(Distortion::MotionTile(distort::motion_tile_plan(values))),
    },
    PlanSpec {
        name: "wrap",
        plan: |values, _| Plan::Distort(Distortion::Wrap(distort::wrap_plan(values))),
    },
    PlanSpec {
        name: "spherize",
        plan: |values, _| Plan::Distort(Distortion::Spherize(distort::spherize_plan(values))),
    },
    PlanSpec {
        name: "mirror",
        plan: |values, _| Plan::Distort(Distortion::Mirror(distort::mirror_plan(values))),
    },
    PlanSpec {
        name: "bezier-warp",
        plan: |values, _| Plan::Distort(Distortion::BezierWarp(distort::bezier_warp_plan(values))),
    },
    PlanSpec {
        name: "ramp",
        plan: |values, space| Plan::Ramp(generate::ramp_plan(values, space)),
    },
    PlanSpec {
        name: "four-color",
        plan: |values, space| Plan::FourColor(generate::four_color_plan(values, space)),
    },
    PlanSpec {
        name: "grid",
        plan: |values, space| Plan::Grid(generate::grid_plan(values, space)),
    },
    PlanSpec {
        name: "block-dissolve",
        plan: |values, space| Plan::BlockDissolve(generate::block_dissolve_plan(values, space)),
    },
    PlanSpec {
        name: "venetian-blinds",
        plan: |values, space| Plan::VenetianBlinds(generate::venetian_blinds_plan(values, space)),
    },
    PlanSpec {
        name: "linear-wipe",
        plan: |values, space| Plan::LinearWipe(generate::linear_wipe_plan(values, space)),
    },
    PlanSpec {
        name: "iris-wipe",
        plan: |values, space| Plan::IrisWipe(generate::iris_wipe_plan(values, space)),
    },
    PlanSpec {
        name: "fractal-noise",
        plan: |values, space| Plan::FractalNoise(generate::fractal_noise_plan(values, space)),
    },
    PlanSpec {
        name: "beam",
        plan: |values, space| Plan::Beam(generate::beam_plan(values, space)),
    },
    PlanSpec {
        name: "radial-blur",
        plan: |values, space| Plan::Radial(radial::radial_blur_plan(values, space)),
    },
    PlanSpec {
        name: "vector-blur",
        plan: |values, space| Plan::Vector(vector::vector_blur_plan(values, space)),
    },
    PlanSpec {
        name: "lens-blur",
        plan: |values, space| Plan::Lens(lens::lens_blur_plan(values, space)),
    },
    PlanSpec {
        name: "bevel",
        plan: |values, space| Plan::Bevel(light::bevel_plan(values, space)),
    },
    PlanSpec {
        name: "emboss",
        plan: |values, space| Plan::Emboss(emboss::emboss_plan(values, space)),
    },
    PlanSpec {
        name: "roughen-edges",
        plan: |values, space| Plan::RoughenEdges(roughen::roughen_edges_plan(values, space)),
    },
    PlanSpec {
        name: "wave-warp",
        plan: |values, space| {
            Plan::Distort(Distortion::WaveWarp(distort::wave_warp_plan(values, space)))
        },
    },
    PlanSpec {
        name: "add-noise",
        plan: |values, space| Plan::Noise(noise::noise_plan(values, space)),
    },
    PlanSpec {
        name: "composite-original",
        plan: |values, space| {
            Plan::CompositeOriginal(composite::composite_original_plan(values, space))
        },
    },
    PlanSpec {
        name: "radial-fast-blur",
        plan: |values, _| Plan::RadialFastBlur(radial::radial_fast_blur_plan(values)),
    },
];

impl Effect {
    /// The steps it runs on pixels in `space`, when it has a row in
    /// [`PLANS`].
    pub fn plan(&self, space: &Space) -> Option<Plan> {
        let name = self.spec().name;
        PLANS
            .iter()
            .find(|row| row.name == name)
            .map(|row| (row.plan)(self.values(), space))
    }

    /// Whether it has a row in [`PLANS`].
    pub fn has_plan(&self) -> bool {
        let name = self.spec().name;
        PLANS.iter().any(|row| row.name == name)
    }
}

#[cfg(test)]
#[path = "../tests/unit/plan.rs"]
mod tests;
