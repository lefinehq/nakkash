//! Lights on 3D planes ([D159]): one shading function, [`shade`], that
//! every lit surface shares, and the pass that runs it over a plane's
//! buffer px by px before the buffer is laid through its projection.
//!
//! What a kind of light does at a point is one row of [`LIGHTS`], and how
//! a light fades with distance one row of [`FALLOFFS`], in the order and
//! with the names of the scene format's `LIGHT_KINDS` and `FALLOFFS`; the
//! shading never asks which kind a light is.
//!
//! Shading reads and writes straight colour in the working space, as
//! blending does, and keeps alpha. It is `f64` arithmetic in a fixed order,
//! so a plane shades the same on every run and every thread count.
//!
//! [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md

use std::fmt;
use std::sync::Arc;

use vello_cpu::kurbo::{Affine, Point};

use crate::par;
use crate::pixels::Pixels;
use crate::shadow::{self, Caster, Receiver};

/// A vector of space, `[x, y, z]`.
pub type Vec3 = [f64; 3];

/// What one light gives a point: where it comes from and how much of it
/// arrives.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Incident {
    /// The unit vector from the point towards the light; `None` for light
    /// from no direction, which adds to the point's ambient term.
    pub direction: Option<Vec3>,
    /// The share of the light's intensity that arrives, 0 to 1.
    pub amount: f64,
}

/// One kind of light on the drawing side.
pub struct LightRow {
    /// The name scenes write, the scene format's row of the same place.
    pub name: &'static str,
    /// What `light` gives the point `point` of a surface whose normal there
    /// is `normal`.
    pub incident: fn(light: &Light, point: Vec3, normal: Vec3) -> Incident,
}

impl fmt::Debug for LightRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

/// Every kind of light, in the scene format's order.
pub static LIGHTS: [LightRow; 4] = [
    LightRow {
        name: "ambient",
        incident: |_, _, _| Incident {
            direction: None,
            amount: 1.0,
        },
    },
    LightRow {
        name: "directional",
        incident: |light, _, _| Incident {
            direction: Some(scale(light.direction, -1.0)),
            amount: 1.0,
        },
    },
    LightRow {
        name: "point",
        incident: |light, point, normal| from_position(light, point, normal).0,
    },
    LightRow {
        name: "spot",
        incident: spot,
    },
];

/// The index in [`LIGHTS`] of the kind of light called `name`.
pub fn light_index(name: &str) -> Option<usize> {
    LIGHTS.iter().position(|row| row.name == name)
}

/// The index in [`FALLOFFS`] of the falloff called `name`.
pub fn falloff_index(name: &str) -> Option<usize> {
    FALLOFFS.iter().position(|row| row.name == name)
}

/// The light from `light`'s position at `point`, faded by its falloff,
/// and the unit vector from the light to the point. A point at the light
/// takes it head on, along `normal`.
fn from_position(light: &Light, point: Vec3, normal: Vec3) -> (Incident, Vec3) {
    let to = sub(light.position, point);
    let distance = length(to);
    let towards = match distance > 0.0 {
        true => scale(to, 1.0 / distance),
        false => normal,
    };
    let fade = (FALLOFFS[light.falloff].fade)(distance, light.radius);
    let incident = Incident {
        direction: Some(towards),
        amount: fade,
    };
    (incident, scale(towards, -1.0))
}

/// A spot light: a point light within its cone, whose edge fades in over
/// `cone-feather` degrees inside it, and past which it fades out over
/// `cone-spill` degrees by the cosine of the angle ([D458]).
///
/// [D458]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D458-scenes-of-letters-and-lights-in-space.md
fn spot(light: &Light, point: Vec3, normal: Vec3) -> Incident {
    let (incident, out) = from_position(light, point, normal);
    let angle = dot(out, light.direction)
        .clamp(-1.0, 1.0)
        .acos()
        .to_degrees();
    let half = light.cone / 2.0;
    let feather = light.cone_feather.min(half);
    let inside = match feather > 0.0 {
        _ if angle > half && light.cone_spill > 0.0 => {
            let [at, edge, end] =
                [angle, half, half + light.cone_spill].map(|a| a.min(180.0).to_radians().cos());
            ((at - end) / (edge - end)).max(0.0)
        }
        true => 1.0 - smoothstep(half - feather, half, angle),
        false => f64::from(u8::from(angle <= half)),
    };
    Incident {
        amount: incident.amount * inside,
        ..incident
    }
}

/// One way a light fades with distance on the drawing side.
pub struct FalloffRow {
    /// The name scenes write, the scene format's row of the same place.
    pub name: &'static str,
    /// The share of the light left at distance `d` for a radius `r`.
    pub fade: fn(d: f64, r: f64) -> f64,
}

impl fmt::Debug for FalloffRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

/// The distance, in px, within which a light that has no most of its own
/// gets no stronger.
const NEAREST: f64 = 1e-3;

/// Every falloff, in the scene format's order.
pub static FALLOFFS: [FalloffRow; 5] = [
    FalloffRow {
        name: "none",
        fade: |_, _| 1.0,
    },
    FalloffRow {
        name: "smooth",
        fade: |d, r| {
            let t = d / r;
            match t < 1.0 {
                true => (1.0 - t * t).powi(2),
                false => 0.0,
            }
        },
    },
    FalloffRow {
        name: "inverse-square",
        fade: |d, r| r * r / (r * r + d * d),
    },
    FalloffRow {
        name: "inverse",
        fade: |d, r| r / d.max(NEAREST),
    },
    FalloffRow {
        name: "square-law",
        fade: |d, r| (r / d.max(NEAREST)).powi(2),
    },
];

/// One light, placed in its composition's space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    /// Its kind: the index of its row in [`LIGHTS`].
    pub kind: usize,
    /// How it fades: the index of its row in [`FALLOFFS`].
    pub falloff: usize,
    /// Its colour, straight red, green and blue in the working space.
    pub color: Vec3,
    /// How strong it is.
    pub intensity: f64,
    /// Where it is.
    pub position: Vec3,
    /// The way it shines, a unit vector.
    pub direction: Vec3,
    /// The distance its falloff is measured against, in px.
    pub radius: f64,
    /// The whole angle of its cone, in degrees, for a spot light.
    pub cone: f64,
    /// How far inside its cone's edge it fades in, in degrees.
    pub cone_feather: f64,
    /// How far past that edge it fades out, in degrees.
    pub cone_spill: f64,
    /// How much of its light a shadow takes, 0 to 1; 0 casts none.
    pub shadow: f64,
    /// How wide the soft edge of its shadows is, as a share of the side of
    /// what it sees.
    pub shadow_softness: f64,
    /// How much of that side a surface is let off its own shadow by.
    pub shadow_bias: f64,
}

/// How lights shade a surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Material {
    /// How much of the ambient lights it takes.
    pub ambient: f64,
    /// How much light it gives back by the angle the light falls at.
    pub diffuse: f64,
    /// How bright its highlights are.
    pub specular: f64,
    /// How tight its highlights are, the Blinn–Phong exponent.
    pub shininess: f64,
    /// How much its highlights take its own colour, 0 to 1.
    pub metal: f64,
    /// How bright the light from behind it shows at a grazing angle.
    pub rim: f64,
    /// How tight its rim is to its grazing edge.
    pub rim_power: f64,
    /// How many even steps its diffuse shading is cut into; 0 for none.
    pub bands: u32,
    /// How much of a step its band edges soften over, 0 to 1.
    pub band_softness: f64,
    /// The colour of its highlights under white light.
    pub specular_color: Vec3,
    /// How far a surface seen from behind is lit as it would be from before
    /// it, 0 to 1; at 0 its back has the light of its front.
    pub two_sided: f64,
}

/// Which depths in front of the camera a surface shows at ([D461]).
///
/// [D461]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D461-a-camera-cuts-what-is-too-near-and-fades-what-is-far.md
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Depths {
    /// The way the camera looks, a unit vector.
    pub way: Vec3,
    /// Nothing nearer shows.
    pub near: f64,
    /// Where it is whole.
    pub opaque: f64,
    /// Where it is gone; the same as `opaque` fades nothing.
    pub clear: f64,
}

impl Depths {
    /// How much of a surface shows that is `from` the eye: all of it at
    /// `opaque`, none at `clear`, between them by the smooth step.
    pub fn share(&self, from: Vec3) -> f64 {
        let depth = dot(from, self.way);
        // What stands as near as that is cut too, within a rounding.
        if depth <= self.near * (1.0 + 1e-6) {
            return 0.0;
        }
        match self.opaque == self.clear {
            true => 1.0,
            false => smoothstep(self.clear, self.opaque, depth),
        }
    }
}

/// A plane's lighting: what the shading pass needs to light its buffer.
#[derive(Debug, Clone, PartialEq)]
pub struct Lighting {
    /// From the layer's own coordinates to its composition's space, a
    /// 4 × 4 matrix by columns.
    pub world: [[f64; 4]; 4],
    /// Where the camera is, in the composition's space.
    pub eye: Vec3,
    /// The lights of its composition; none leaves its colours as they are.
    pub lights: Arc<[Light]>,
    /// How they shade it.
    pub material: Material,
    /// The depths it shows at; `None` shows it at all of them.
    pub depths: Option<Depths>,
    /// What keeps the light of those that cast shadows from it ([D488]).
    ///
    /// [D488]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D488-a-spot-light-casts-shadows.md
    pub casters: Arc<[Caster]>,
    /// Which of those it is itself.
    pub own: Option<usize>,
}

/// What lights a point of a surface.
#[derive(Clone, Copy)]
pub(crate) struct Under<'a> {
    material: &'a Material,
    lights: &'a [Light],
    casters: &'a [Caster],
    own: Option<usize>,
    eye: Vec3,
}

impl<'a> Under<'a> {
    /// What `lighting` lights a surface by.
    pub(crate) fn of(lighting: &'a Lighting) -> Under<'a> {
        Under {
            material: &lighting.material,
            lights: &lighting.lights,
            casters: &lighting.casters,
            own: lighting.own,
            eye: lighting.eye,
        }
    }
}

/// The colour `colour` of a surface of `material` at `point`, whose normal
/// there is `normal`, seen from `eye` and lit by `lights`: straight red,
/// green and blue, each kept within 0 to 1.
///
/// The normal is turned to face the eye, so a surface seen from behind is
/// lit as its back. With `v` the unit vector to the eye, and for each
/// light `l` the unit vector to it, `L` its colour and `k` its intensity
/// times what arrives:
///
/// ```text
/// A   = Σ ambient lights  k · L
/// D   = max(0, n·l), cut into `bands`
/// S   = max(0, n·h)^shininess,  h = unit(l + v), where n·l > 0
/// R   = (1 − max(0, n·v))^rim-power · max(0, −l·v)
/// out = c · (ambient · A + diffuse · Σ k L D)
///     + specular · specular-color · Σ k mix(L, c·L, metal) S
///     + rim · Σ k L R
/// ```
pub fn shade(
    material: &Material,
    lights: &[Light],
    point: Vec3,
    normal: Vec3,
    eye: Vec3,
    colour: Vec3,
) -> Vec3 {
    let under = Under {
        material,
        lights,
        casters: &[],
        own: None,
        eye,
    };
    lit(&under, point, normal, colour).map(|c| c.min(1.0))
}

/// [`shade`] before what is brighter than white is cut to it.
pub(crate) fn lit(under: &Under<'_>, point: Vec3, normal: Vec3, colour: Vec3) -> Vec3 {
    let turned = under.material.two_sided;
    let before = dot(normal, sub(under.eye, point)) >= 0.0;
    if before || turned <= 0.0 {
        return shade_faced(under, point, normal, colour);
    }
    let faced = shade_faced(under, point, scale(normal, -1.0), colour);
    if turned >= 1.0 {
        return faced;
    }
    let unturned = shade_faced(under, point, normal, colour);
    std::array::from_fn(|c| unturned[c] + (faced[c] - unturned[c]) * turned)
}

/// [`lit`] with the normal `n` as it is, though the eye may be behind it:
/// the inside of a wall is as bright as its outside.
fn shade_faced(under: &Under<'_>, point: Vec3, n: Vec3, colour: Vec3) -> Vec3 {
    let Under {
        material,
        lights,
        casters,
        own,
        eye,
    } = *under;
    if lights.is_empty() {
        return colour;
    }
    let v = unit(sub(eye, point)).unwrap_or(n);
    let facing = dot(n, v).max(0.0);
    let grazing = (1.0 - facing).powf(material.rim_power);
    let mut ambient = [0.0; 3];
    let mut diffuse = [0.0; 3];
    let mut specular = [0.0; 3];
    let mut rim = [0.0; 3];
    for light in lights {
        let incident = (LIGHTS[light.kind].incident)(light, point, n);
        let mut k = light.intensity * incident.amount;
        let Some(l) = incident.direction else {
            add(&mut ambient, scale(light.color, k));
            continue;
        };
        let lit = dot(n, l);
        if light.shadow > 0.0 && k != 0.0 && (lit > 0.0 || material.rim > 0.0) {
            let at = Receiver {
                point,
                normal: n,
                own,
            };
            k *= 1.0 - light.shadow.min(1.0) * shadow::dark(light, casters, &at);
        }
        let d = banded(lit.max(0.0), material.bands, material.band_softness);
        add(&mut diffuse, scale(light.color, k * d));
        if lit > 0.0
            && let Some(h) = unit([l[0] + v[0], l[1] + v[1], l[2] + v[2]])
        {
            let s = k * dot(n, h).max(0.0).powf(material.shininess);
            for c in 0..3 {
                let tint = light.color[c] * (1.0 - material.metal)
                    + colour[c] * light.color[c] * material.metal;
                specular[c] += s * tint;
            }
        }
        let behind = (-dot(l, v)).max(0.0);
        add(&mut rim, scale(light.color, k * grazing * behind));
    }
    std::array::from_fn(|c| {
        let out = colour[c] * (material.ambient * ambient[c] + material.diffuse * diffuse[c])
            + material.specular * material.specular_color[c] * specular[c]
            + material.rim * rim[c];
        out.max(0.0)
    })
}

/// The colour `lit` of a surface of which `shown` shows, and how opaque it
/// is: light brighter than white stays white as it fades until as little of
/// it is left, and is as opaque as it is bright.
pub(crate) fn faded(lit: Vec3, shown: f64) -> (Vec3, f64) {
    if shown >= 1.0 {
        return (lit.map(|c| c.min(1.0)), 1.0);
    }
    let left = lit.map(|c| (c * shown).min(1.0));
    let opaque = left.iter().fold(shown, |most, c| most.max(*c));
    match opaque > 0.0 {
        true => (left.map(|c| c / opaque), opaque),
        false => ([0.0; 3], 0.0),
    }
}

/// `d`, a diffuse term from 0 to 1, cut into `bands` even steps: `ceil(d ·
/// bands) / bands`, so a lit point takes one of `bands` levels and an
/// unlit one 0. Each step's edge softens over `softness` of a step above
/// it, a smoothstep, so its level is reached at the edge it would have
/// been reached at plus that share. No bands leaves `d` as it is.
pub fn banded(d: f64, bands: u32, softness: f64) -> f64 {
    if bands == 0 {
        return d;
    }
    let n = f64::from(bands);
    let width = softness.clamp(0.0, 1.0) / n;
    let steps: f64 = (0..bands)
        .map(|i| {
            let edge = f64::from(i) / n;
            match width > 0.0 {
                true => smoothstep(edge, edge + width, d),
                false => f64::from(u8::from(d > edge)),
            }
        })
        .sum();
    steps / n
}

/// Shades `pixels`, a plane's buffer of premultiplied colour whose px
/// `local` maps the layer's own coordinates to, by `lighting`: each px's
/// centre is taken back to the layer's coordinates, through its matrix to
/// a point of space, and its straight colour shaded there; alpha is
/// kept, but for what `depths` leave out.
pub fn shade_pixels(pixels: &mut Pixels, lighting: &Lighting, local: Affine) {
    let width = usize::from(pixels.width());
    let back = local.inverse();
    let m = lighting.world;
    let column = |c: usize| [m[c][0], m[c][1], m[c][2]];
    // The plane's normal is the cross of its axes, on the side a viewer
    // who has not moved sees.
    let Some(normal) = unit(cross(column(1), column(0))) else {
        return;
    };
    let (under, eye) = (Under::of(lighting), lighting.eye);
    par::each(pixels.data_mut(), |i, p| {
        let alpha = p[3];
        if alpha.is_nan() || alpha <= 0.0 {
            return;
        }
        let at = back * Point::new((i % width) as f64 + 0.5, (i / width) as f64 + 0.5);
        let point = std::array::from_fn(|r| m[0][r] * at.x + m[1][r] * at.y + m[3][r]);
        let straight = std::array::from_fn(|c| f64::from(p[c] / alpha));
        let bright = lit(&under, point, normal, straight);
        let shown = lighting
            .depths
            .map_or(1.0, |depths| depths.share(sub(point, eye)));
        let (shaded, shown) = faded(bright, shown);
        let alpha = alpha * shown as f32;
        for c in 0..3 {
            p[c] = shaded[c] as f32 * alpha;
        }
        p[3] = alpha;
    });
}

/// What shading one plane's buffer comes to ([D162]), for an accelerator
/// to run as [`shade_pixels`] runs it on the CPU: every place a px of the
/// buffer shows, and every light, measured from the eye, so a kernel in
/// single precision works with the short distances the shading reads
/// rather than with the composition's coordinates.
///
/// [D162]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D162-lights-shade-a-plane-on-the-gpu-where-its-buffer-is.md
#[derive(Debug, Clone, PartialEq)]
pub struct ShadePlan {
    /// The point of space a buffer px's centre `(x, y)` shows, less the
    /// eye: `x · across + y · down + offset`, centres at whole numbers and
    /// a half.
    pub across: Vec3,
    /// See [`ShadePlan::across`].
    pub down: Vec3,
    /// See [`ShadePlan::across`].
    pub offset: Vec3,
    /// The plane's unit normal, as [`shade_pixels`] takes it; the shading
    /// turns it to the eye.
    pub normal: Vec3,
    /// The lights, each placed less the eye.
    pub lights: Vec<Light>,
    /// How they shade the plane.
    pub material: Material,
    /// The depths it shows at.
    pub depths: Option<Depths>,
}

impl ShadePlan {
    /// Whether a plan says all of what `lighting` does: it leaves out
    /// shadows, and backs that are not lit as fronts, which only
    /// [`shade_pixels`] draws.
    pub fn says(lighting: &Lighting) -> bool {
        let casts = lighting.lights.iter().any(|light| light.shadow > 0.0);
        (!casts || lighting.casters.is_empty()) && lighting.material.two_sided >= 1.0
    }

    /// The plan of a buffer whose px `local` maps the layer's own
    /// coordinates to, lit by `lighting`; `None` for a plane with no
    /// normal (seen edge on, or of no size), which [`shade_pixels`] leaves
    /// as it is.
    pub fn new(lighting: &Lighting, local: Affine) -> Option<ShadePlan> {
        let m = lighting.world;
        let column = |c: usize| [m[c][0], m[c][1], m[c][2]];
        let normal = unit(cross(column(0), column(1)))?;
        let [a, b, c, d, e, f] = local.inverse().as_coeffs();
        let eye = lighting.eye;
        let across = std::array::from_fn(|r| m[0][r] * a + m[1][r] * b);
        let down = std::array::from_fn(|r| m[0][r] * c + m[1][r] * d);
        let offset = std::array::from_fn(|r| m[0][r] * e + m[1][r] * f + m[3][r] - eye[r]);
        let lights = lighting
            .lights
            .iter()
            .map(|light| Light {
                position: sub(light.position, eye),
                ..*light
            })
            .collect();
        Some(ShadePlan {
            across,
            down,
            offset,
            normal,
            lights,
            material: lighting.material,
            depths: lighting.depths,
        })
    }
}

/// As [`shade_pixels`], for a buffer the rasteriser drew in 8 bits: each
/// channel then rounded to a whole level, kept within its alpha, and
/// widened back, as the painter lays such a buffer once it is shaded.
pub fn shade_levels(pixels: &mut Pixels, lighting: &Lighting, local: Affine) {
    shade_pixels(pixels, lighting, local);
    *pixels = Pixels::from_pixmap(&pixels.to_pixmap());
}

/// The colour `colour` of a surface at `point` of a layer's own space,
/// whose outward normal there is `normal` in that space, shaded by
/// `lighting` ([`shade`]): the point carried to the composition's space by
/// the lighting's matrix, the normal by the inverse transpose of its turn
/// and stretch. Seen from `behind` it is as bright as from before it.
/// With it comes how much of it shows at its depth.
pub(crate) fn shade_local(
    lighting: &Lighting,
    point: Vec3,
    normal: Vec3,
    colour: Vec3,
    behind: bool,
) -> (Vec3, f64) {
    let m = &lighting.world;
    let column = |c: usize| [m[c][0], m[c][1], m[c][2]];
    let (a, b, c) = (column(0), column(1), column(2));
    let p = point;
    let at = std::array::from_fn(|r| a[r] * p[0] + b[r] * p[1] + c[r] * p[2] + m[3][r]);
    let carried = [cross(b, c), cross(c, a), cross(a, b)];
    let n: Vec3 = std::array::from_fn(|r| {
        carried[0][r] * normal[0] + carried[1][r] * normal[1] + carried[2][r] * normal[2]
    });
    let n = unit(n).unwrap_or_else(|| unit(sub(lighting.eye, at)).unwrap_or(normal));
    // A mirrored matrix turns the carried normal inside out.
    let n = match dot(a, cross(b, c)) < 0.0 {
        true => scale(n, -1.0),
        false => n,
    };
    let shaded = if behind { shade_faced } else { lit };
    let colour = shaded(&Under::of(lighting), at, n, colour);
    let shown = lighting
        .depths
        .map_or(1.0, |depths| depths.share(sub(at, lighting.eye)));
    faded(colour, shown)
}

/// Writes what `lighting` is into `h`, for its layer's identity
/// ([`crate::identity`]).
pub(crate) fn ident(h: &mut crate::identity::Hasher, lighting: &Lighting) {
    let Lighting {
        world,
        eye,
        lights,
        material,
        depths,
        casters,
        own,
    } = lighting;
    world.iter().flatten().for_each(|&x| h.f64(x));
    eye.iter().for_each(|&x| h.f64(x));
    h.all(lights, |h, light| {
        let Light {
            kind,
            falloff,
            color,
            intensity,
            position,
            direction,
            radius,
            cone,
            cone_feather,
            cone_spill,
            shadow,
            shadow_softness,
            shadow_bias,
        } = *light;
        h.text(LIGHTS[kind].name);
        h.text(FALLOFFS[falloff].name);
        for x in color.into_iter().chain(position).chain(direction) {
            h.f64(x);
        }
        let shadows = [shadow, shadow_softness, shadow_bias];
        let own = [intensity, radius, cone, cone_feather, cone_spill];
        own.into_iter().chain(shadows).for_each(|x| h.f64(x));
    });
    h.all(casters, shadow::ident);
    h.option(own.as_ref(), |h, &own| h.u32(own as u32));
    let Material {
        ambient,
        diffuse,
        specular,
        shininess,
        metal,
        rim,
        rim_power,
        bands,
        band_softness,
        specular_color,
        two_sided,
    } = *material;
    for x in [
        ambient,
        diffuse,
        specular,
        shininess,
        metal,
        rim,
        rim_power,
        band_softness,
        two_sided,
    ] {
        h.f64(x);
    }
    specular_color.iter().for_each(|&x| h.f64(x));
    h.u32(bands);
    h.bool(depths.is_some());
    if let Some(Depths {
        way,
        near,
        opaque,
        clear,
    }) = *depths
    {
        for x in way.into_iter().chain([near, opaque, clear]) {
            h.f64(x);
        }
    }
}

/// The smooth step from 0 at `a` to 1 at `b`.
fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(crate) fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn scale(a: Vec3, k: f64) -> Vec3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn add(to: &mut Vec3, a: Vec3) {
    for c in 0..3 {
        to[c] += a[c];
    }
}

pub(crate) fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(crate) fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(crate) fn length(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}

/// `a` scaled to length 1; `None` for a vector of no length.
pub(crate) fn unit(a: Vec3) -> Option<Vec3> {
    let l = length(a);
    (l > 0.0 && l.is_finite()).then(|| scale(a, 1.0 / l))
}

#[cfg(test)]
#[path = "../tests/unit/shade.rs"]
mod tests;
