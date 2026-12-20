//! Lighting: effects that shade a layer as if it had depth. `bevel` raises
//! the layer's alpha into a surface that slopes up from its outline and
//! lights it from one side; `blob` cuts the layer to a softened level of
//! another layer and lights that level as a raised surface ([D139]).
//!
//! The surface is worked out on the frame's grid from the layer's alpha:
//! how far each pixel lies inside its outline, by an exact Euclidean
//! distance transform (Felzenszwalb and Huttenlocher, "Distance transforms
//! of sampled functions", 2012), rising over the bevel's thickness.
//!
//! [D139]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D139-a-blob-is-a-softened-level-lit-as-a-surface.md

use crate::blur::{self, Edges, SIGMA_PER_SOFTNESS};
use crate::channel::{Level, Reading};
use crate::colour::{choice, number, rgb};
use crate::effect::{ParamValue, Space};
use crate::par;
use crate::pixels::Pixels;

/// Far beyond any grid: the squared distance of a pixel with no outline
/// near it.
pub(crate) const FAR: f64 = 1e20;

/// The squared distance of each sample of `f` to the nearest point at
/// which `f` is 0, along one line of the grid, where `f` is 0 or [`FAR`]:
/// the lower envelope of the parabolas rooted at each sample.
pub(crate) fn edt_1d(f: &[f64], out: &mut [f64]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut roots = vec![0usize; n];
    let mut bounds = vec![0.0f64; n + 1];
    let mut k = 0;
    bounds[0] = f64::NEG_INFINITY;
    bounds[1] = f64::INFINITY;
    for q in 1..n {
        let meet = |p: usize| {
            ((f[q] + (q * q) as f64) - (f[p] + (p * p) as f64)) / (2.0 * (q as f64 - p as f64))
        };
        let mut s = meet(roots[k]);
        while s <= bounds[k] {
            k -= 1;
            s = meet(roots[k]);
        }
        k += 1;
        roots[k] = q;
        bounds[k] = s;
        bounds[k + 1] = f64::INFINITY;
    }
    k = 0;
    for (q, d) in out.iter_mut().enumerate() {
        while bounds[k + 1] < q as f64 {
            k += 1;
        }
        let p = roots[k];
        *d = (q as f64 - p as f64).powi(2) + f[p];
    }
}

/// Exact two-dimensional squared Euclidean distance transform over a
/// `width` × `height` grid initialized to `0.0` at seeds and [`FAR`] elsewhere.
pub(crate) fn edt_2d(width: usize, height: usize, squared: &mut [f64]) {
    if width == 0 || height == 0 {
        return;
    }
    let mut column = vec![0.0; height];
    let mut done = vec![0.0; height];
    for x in 0..width {
        for y in 0..height {
            column[y] = squared[y * width + x];
        }
        edt_1d(&column, &mut done);
        for y in 0..height {
            squared[y * width + x] = done[y];
        }
    }
    let mut row = vec![0.0; width];
    for y in 0..height {
        edt_1d(&squared[y * width..(y + 1) * width], &mut row);
        squared[y * width..(y + 1) * width].copy_from_slice(&row);
    }
}

/// How far, in pixels of the grid, each pixel lies inside the outline
/// where alpha crosses one half; 0 outside it.
fn depth(pixels: &Pixels) -> Vec<f64> {
    let (width, height) = (usize::from(pixels.width()), usize::from(pixels.height()));
    let inside: Vec<bool> = pixels.data().iter().map(|p| p[3] >= 0.5).collect();
    let mut squared: Vec<f64> = inside.iter().map(|&i| if i { FAR } else { 0.0 }).collect();
    edt_2d(width, height, &mut squared);
    // Half a pixel less: the outline runs between the last pixel inside
    // and the first outside.
    squared
        .iter()
        .zip(&inside)
        .map(|(d, &i)| if i { (d.sqrt() - 0.5).max(0.0) } else { 0.0 })
        .collect()
}

/// `bevel`'s plan: the layer's alpha raised into a surface that rises
/// from its outline over `thickness` px of the grid, flat beyond, lit by
/// light of `light`'s colour coming from `toward` on the grid. A slope
/// facing the light goes towards the light's colour, one facing away
/// towards black, each by `intensity` times how squarely it faces it;
/// flat parts keep their colour, and alpha stays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bevel {
    /// How far the surface rises from the outline, in px of the grid.
    pub thickness: f64,
    /// How strongly the light and its shade colour the slopes.
    pub intensity: f32,
    /// Towards the light, on the grid: y grows downwards.
    pub toward: [f64; 2],
    /// The light's straight colour.
    pub light: [f32; 3],
}

impl Bevel {
    /// Whether it changes nothing: no thickness or no intensity.
    pub fn none(&self) -> bool {
        self.thickness <= 0.0 || self.intensity <= 0.0
    }
}

/// [`Bevel`] from `bevel`'s values in `space`: `thickness` px of the
/// layer, the light from `angle` degrees clockwise from straight up.
pub(crate) fn bevel_plan(values: &[ParamValue], space: &Space) -> Bevel {
    let scale = space.transform.determinant().abs().sqrt();
    let (sin, cos) = f64::from(number(values, 1)).to_radians().sin_cos();
    Bevel {
        thickness: f64::from(number(values, 0)) * scale,
        intensity: number(values, 3),
        toward: [sin, -cos],
        light: rgb(values, 2),
    }
}

/// `bevel`, see [`Bevel`].
pub(crate) fn bevel(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = bevel_plan(values, space);
    if plan.none() {
        return;
    }
    let Bevel {
        thickness,
        intensity,
        toward,
        light,
    } = plan;
    let (width, height) = (usize::from(pixels.width()), usize::from(pixels.height()));
    let depth = depth(pixels);
    let rise = |x: usize, y: usize| (depth[y * width + x] / thickness).min(1.0);
    for y in 0..height {
        for x in 0..width {
            let p = &mut pixels.data_mut()[y * width + x];
            let a = p[3];
            if a <= 0.0 {
                continue;
            }
            // The slope across the surface, downhill, in rises per
            // thickness: 1 on a bevel that rises its full height across
            // its thickness.
            let at = |dx: isize, dy: isize| {
                let nx = (x as isize + dx).clamp(0, width as isize - 1) as usize;
                let ny = (y as isize + dy).clamp(0, height as isize - 1) as usize;
                rise(nx, ny)
            };
            let downhill = [
                -(at(1, 0) - at(-1, 0)) / 2.0 * thickness,
                -(at(0, 1) - at(0, -1)) / 2.0 * thickness,
            ];
            let facing = (downhill[0] * toward[0] + downhill[1] * toward[1]).clamp(-1.0, 1.0);
            let k = (facing as f32) * intensity;
            for c in 0..3 {
                p[c] = match k >= 0.0 {
                    true => p[c] + (light[c] * a - p[c]) * k,
                    false => p[c] * (1.0 + k),
                };
            }
        }
    }
}

/// The levels of `blob`'s `level` setting, in the order of its choices.
const BLOB_LEVELS: [Level; 6] = [
    Level::Alpha,
    Level::Red,
    Level::Green,
    Level::Blue,
    Level::Luminance,
    Level::Lightness,
];

/// How much of the layer's colour one percent of `blob`'s `ambient` keeps
/// unlit: its scale runs to 200, the colour as it is. Fitted on m819
/// against a percent of the colour, a third of it and half of it ([D139]).
///
/// [D139]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D139-a-blob-is-a-softened-level-lit-as-a-surface.md
pub const BLOB_AMBIENT_PER_PERCENT: f32 = 1.0 / 200.0;

/// How high `blob`'s surface stands where its level is 1, in standard
/// deviations of its softening: its slopes do not change with the
/// softness or the layer's scale.
pub const BLOB_RELIEF: f64 = 1.0;

/// `blob`'s plan: a level of the blob layer (the layer's own drawing when
/// it reads none), softened by a Gaussian, cuts the layer where it falls
/// below `cut`, and stands as a surface `relief` px high where it is 1.
/// The surface is lit by a distant light: the layer's straight colour
/// takes `ambient` of itself, `diffuse` of itself in the light as squarely
/// as the surface faces it, and a highlight of `specular` around the
/// mirror direction, as wide as `roughness` (a Beckmann distribution),
/// coloured from the light's colour to the layer's by `metal`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blob {
    /// The level of the blob layer read, over black.
    pub level: Level,
    /// The softening's standard deviation, in px of the grid.
    pub sigma: f32,
    /// The softened level, 0 to 1, below which the layer is cut away.
    pub cut: f32,
    /// How high the surface stands where the level is 1, in px of the grid.
    pub relief: f64,
    /// Towards the light, a unit vector on the grid: x right, y down, z
    /// towards the viewer.
    pub toward: [f64; 3],
    /// The light's straight colour.
    pub light: [f32; 3],
    /// The light's intensity: 1 at 100 %.
    pub intensity: f32,
    /// How much of the layer's colour shows unlit, 0 to 1.
    pub ambient: f32,
    /// How much of the light the surface gives back as it faces it, 0 to 1.
    pub diffuse: f32,
    /// How bright the highlight is, 0 to 1.
    pub specular: f32,
    /// The highlight's width: the Beckmann slope spread, above 0.
    pub roughness: f64,
    /// How far the highlight takes the layer's colour rather than the
    /// light's, 0 to 1.
    pub metal: f32,
}

/// [`Blob`] from `blob`'s values in `space`: `softness` and the relief in
/// px of the layer, `cut-away` in percent of the level, the light from
/// `direction` degrees clockwise from straight up, `height` degrees above
/// the layer's plane (90 straight in front of it, past 90 leaning over to
/// the far side), `ambient` in [`BLOB_AMBIENT_PER_PERCENT`], `intensity`,
/// `diffuse`, `specular` and `metal` in percent. The softening is a
/// Gaussian of [`SIGMA_PER_SOFTNESS`] px per unit, as a shadow's.
pub(crate) fn blob_plan(values: &[ParamValue], space: &Space) -> Blob {
    let scale = space.transform.determinant().abs().sqrt() as f32;
    let sigma = number(values, 0) * SIGMA_PER_SOFTNESS * scale;
    let (sin, cos) = f64::from(number(values, 4)).to_radians().sin_cos();
    let (rise, flat) = f64::from(number(values, 5)).to_radians().sin_cos();
    let intensity = number(values, 2) / 100.0;
    Blob {
        level: BLOB_LEVELS[choice(values, 11)],
        sigma,
        cut: (number(values, 1) / 100.0).clamp(0.0, 1.0),
        relief: BLOB_RELIEF * f64::from(sigma),
        toward: [sin * flat, -cos * flat, rise],
        light: rgb(values, 3),
        intensity,
        ambient: number(values, 6) * BLOB_AMBIENT_PER_PERCENT,
        diffuse: number(values, 7) / 100.0,
        specular: number(values, 8) / 100.0,
        roughness: f64::from(number(values, 9)),
        metal: number(values, 10) / 100.0,
    }
}

/// `blob`, see [`Blob`]. The blob layer is read where it lies on the grid
/// under each pixel. The cut is a contour of the softened level, smoothed
/// across one px; the surface's slope is the level's, by central
/// differences, times the relief.
pub(crate) fn blob(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = blob_plan(values, space);
    let (width, height) = (usize::from(pixels.width()), usize::from(pixels.height()));
    let source = match &space.input {
        Some(input) => input.pixels(),
        None => &*pixels,
    };
    let read = |i: usize| {
        let (x, y) = (i % width, i / width);
        let p = source.get(x as i64, y as i64);
        plan.level.of(p, Reading::OverBlack)
    };
    let mut field = Pixels::made(pixels.width(), pixels.height(), |i| [read(i); 4]);
    if plan.sigma > 0.0 {
        blur::gaussian(&mut field, [plan.sigma; 2], Edges::Transparent);
    }
    let level = |x: usize, y: usize| f64::from(field.data()[y * width + x][0]);
    let Blob {
        cut,
        relief,
        toward,
        light,
        intensity,
        ambient,
        diffuse,
        specular,
        roughness,
        metal,
        ..
    } = plan;
    // Halfway between the light and the viewer, for the highlight.
    let half = {
        let h = [toward[0], toward[1], toward[2] + 1.0];
        let n = (h[0] * h[0] + h[1] * h[1] + h[2] * h[2]).sqrt();
        match n > 0.0 {
            true => h.map(|c| c / n),
            false => [0.0, 0.0, 1.0],
        }
    };
    let shaded = par::map(pixels.data(), |i, p: &[f32; 4]| {
        let a = p[3];
        if a <= 0.0 {
            return *p;
        }
        let (x, y) = (i % width, i / width);
        let at = |dx: isize, dy: isize| {
            let nx = (x as isize + dx).clamp(0, width as isize - 1) as usize;
            let ny = (y as isize + dy).clamp(0, height as isize - 1) as usize;
            level(nx, ny)
        };
        let slope = [(at(1, 0) - at(-1, 0)) / 2.0, (at(0, 1) - at(0, -1)) / 2.0];
        // The cut: the contour where the level crosses `cut`, one px wide.
        let across = slope[0].hypot(slope[1]).max(1e-6);
        let kept = ((level(x, y) - f64::from(cut)) / across + 0.5).clamp(0.0, 1.0) as f32;
        if kept <= 0.0 {
            return [0.0; 4];
        }
        let normal = {
            let n = [-slope[0] * relief, -slope[1] * relief, 1.0];
            let l = (n[0] * n[0] + n[1] * n[1] + 1.0).sqrt();
            n.map(|c| c / l)
        };
        let dot = |v: [f64; 3]| normal[0] * v[0] + normal[1] * v[1] + normal[2] * v[2];
        let facing = dot(toward).max(0.0) as f32;
        let mirror = {
            let c = dot(half).clamp(1e-6, 1.0);
            let tan2 = (1.0 - c * c) / (c * c);
            (-tan2 / (roughness * roughness)).exp() as f32
        };
        let mut out = [0.0; 4];
        for c in 0..3 {
            let straight = p[c] / a;
            let tint = light[c] + (straight - light[c]) * metal;
            let lit = straight * (ambient + diffuse * intensity * light[c] * facing)
                + specular * mirror * intensity * tint;
            out[c] = lit.clamp(0.0, 1.0) * a * kept;
        }
        out[3] = a * kept;
        out
    });
    pixels.data_mut().copy_from_slice(&shaded);
}

#[cfg(test)]
#[path = "../tests/unit/light.rs"]
mod tests;
