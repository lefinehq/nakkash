//! Shadows of a spot light ([D488]): how much of its light the things that
//! stand between it and a point keep from there.
//!
//! - **The light's view.** A spot light sees what it shines on as a camera
//!   would, on a square that holds its whole cone, its `cone-spill`
//!   included. The width of a soft edge is a share of that square's side.
//! - **What stands in the way** is cast exactly ([`Caster`]): the rays from
//!   the light through a square of its view round the point, as wide as the
//!   soft edge, are each stopped by a surface nearer to the light than the
//!   point is, or not. The share that is stopped, squared, is how dark the
//!   shadow is there: a soft edge starts gently from the lit side. What is
//!   see-through stops as much of a ray as it is opaque.
//! - **A surface and itself.** The rays round the point meet the surface the
//!   point is on nearer to the light on one side and farther on the other.
//!   That counts only where it is nearer by more than the light's
//!   `shadow-bias` says, by which a surface is let off its own shadow.
//!
//! [D488]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D488-a-spot-light-casts-shadows.md

use crate::shade::{Light, Vec3, cross, dot, sub, unit};
use crate::sphere::Sweep;

/// How many rays a side of the square round a point is cut into where only
/// some of them are stopped.
const FINE: usize = 16;
/// How many rays a side are tried first: where all of them are stopped, or
/// none, so are those between them.
const TRIED: usize = 3;
/// How much nearer to a light than a point, as a share of the point's
/// distance, a surface is that stands before it.
const BEFORE: f64 = 1e-6;
/// The widest half angle a light's view opens to, in degrees.
const WIDEST: f64 = 89.0;

/// Something that keeps light from what is behind it.
#[derive(Debug, Clone, PartialEq)]
pub struct Caster {
    /// From its composition's space to its own, a 4 × 4 matrix by columns.
    pub from_world: [[f64; 4]; 4],
    /// What it is there.
    pub form: Form,
    /// How opaque it is, 0 to 1.
    pub opacity: f64,
}

/// What a caster is in its own space.
#[derive(Debug, Clone, PartialEq)]
pub enum Form {
    /// The surface of a ball round the origin, or the part of it that is
    /// swept.
    Ball {
        /// Its radius, in px.
        radius: f64,
        /// The part of it there is; `None` for all of it.
        sweep: Option<Sweep>,
    },
    /// A flat box from the origin, right and down.
    Sheet {
        /// How wide and how high it is, in px.
        size: [f64; 2],
        /// How round its corners are, in px.
        corner: f64,
    },
}

/// The point a shadow falls on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Receiver {
    /// Where it is.
    pub(crate) point: Vec3,
    /// The normal of its surface, whose side does not matter.
    pub(crate) normal: Vec3,
    /// Which of the casters its surface is of.
    pub(crate) own: Option<usize>,
}

/// A ray from the light in a caster's own space, by the light's axes: its
/// start and what it turns by along each.
struct Local {
    start: Vec3,
    along: Vec3,
    right: Vec3,
    up: Vec3,
}

/// The axes of what a light that shines along `way` sees: to the right and
/// up, level with the scene.
fn view(way: Vec3) -> [Vec3; 2] {
    let right = unit(cross(way, [0.0, 1.0, 0.0])).unwrap_or([1.0, 0.0, 0.0]);
    [right, cross(right, way)]
}

/// How much of the light of `light` the `casters` keep from `at`, 0 to 1.
pub(crate) fn dark(light: &Light, casters: &[Caster], at: &Receiver) -> f64 {
    let from = sub(at.point, light.position);
    let (axes, deep) = (view(light.direction), dot(from, light.direction));
    if casters.is_empty() || deep <= 0.0 {
        return 0.0;
    }
    let [right, up] = axes;
    let (s, t) = (dot(from, right) / deep, dot(from, up) / deep);
    let half = (light.cone / 2.0 + light.cone_spill).min(WIDEST);
    // Half the square round the point, and what a surface is let off, both
    // where the light is a unit away.
    let open = half.to_radians().tan();
    let (reach, let_off) = (light.shadow_softness * open, light.shadow_bias * 2.0 * open);
    let locals: Vec<Local> = casters
        .iter()
        .map(|caster| {
            let turn = |v: Vec3| turned(&caster.from_world, v);
            let [x, y, z] = turn(light.position);
            let [.., moved] = caster.from_world;
            Local {
                start: [x + moved[0], y + moved[1], z + moved[2]],
                along: turn(light.direction),
                right: turn(right),
                up: turn(up),
            }
        })
        .collect();
    // On which side of its surface the light is: a ray meets a ball's once
    // from each.
    let own = at.own.map(|own| {
        let outside = match casters[own].form {
            Form::Ball { .. } => {
                let Local { start, along, .. } = &locals[own];
                let [r, u] = [&locals[own].right, &locals[own].up];
                let way = [0, 1, 2].map(|c| along[c] + s * r[c] + t * u[c]);
                let met = [0, 1, 2].map(|c| start[c] + deep * way[c]);
                dot(met, way) < 0.0
            }
            Form::Sheet { .. } => true,
        };
        (own, outside)
    });
    let until = deep * (1.0 - BEFORE);
    let kept = |ds: f64, dt: f64| {
        let left: f64 = casters
            .iter()
            .zip(&locals)
            .enumerate()
            .map(|(k, (caster, local))| {
                let way = [0, 1, 2]
                    .map(|c| local.along[c] + (s + ds) * local.right[c] + (t + dt) * local.up[c]);
                let own = own.filter(|(own, _)| *own == k).map(|(_, outside)| outside);
                match caster.form.stops(local.start, way, until, own) {
                    true => 1.0 - caster.opacity,
                    false => 1.0,
                }
            })
            .product();
        1.0 - left
    };
    if reach <= 0.0 {
        return kept(0.0, 0.0);
    }
    let own_side = slope(at.normal, light.direction, axes, [s, t]);
    let place = |k: usize, of: usize, ends: bool| match ends {
        true => (k as f64 / (of - 1) as f64 * 2.0 - 1.0) * reach,
        false => ((k as f64 + 0.5) / of as f64 * 2.0 - 1.0) * reach,
    };
    let first = kept(-reach, -reach);
    let even = (0..TRIED * TRIED)
        .all(|k| kept(place(k % TRIED, TRIED, true), place(k / TRIED, TRIED, true)) == first);
    // The share that is kept, and the most any ray keeps.
    let (share, most) = match even {
        true => {
            let own = nearer(own_side, reach, let_off);
            let most = if own > 0.0 { 1.0 } else { first };
            (first + (1.0 - first) * own, most)
        }
        false => {
            let steep = own_side[0].abs().max(own_side[1].abs()) * let_off;
            let (sum, most) = (0..FINE * FINE)
                .map(|k| {
                    let (ds, dt) = (place(k % FINE, FINE, false), place(k / FINE, FINE, false));
                    match own_side[0] * ds + own_side[1] * dt > steep {
                        true => 1.0,
                        false => kept(ds, dt),
                    }
                })
                .fold((0.0, 0.0_f64), |(sum, most), k: f64| (sum + k, most.max(k)));
            (sum / (FINE * FINE) as f64, most)
        }
    };
    if most > 0.0 {
        share * share / most
    } else {
        0.0
    }
}

/// How much nearer the light a flat surface of `normal` comes, by its
/// nearness, per step to the right and up in the light's view from the
/// point it shows at `at`: which way it leans there.
fn slope(normal: Vec3, way: Vec3, [right, up]: [Vec3; 2], [s, t]: [f64; 2]) -> [f64; 2] {
    let (a, b) = (dot(normal, right), dot(normal, up));
    let facing = a * s + b * t + dot(normal, way);
    match facing == 0.0 {
        true => [0.0; 2],
        false => [a / facing, b / facing],
    }
}

/// The share of a square `reach` to each side in which a surface that leans
/// by `slope` is nearer by more than its steeper side's lean over `let_off`.
fn nearer(slope: [f64; 2], reach: f64, let_off: f64) -> f64 {
    let [a, b] = slope.map(f64::abs);
    let (a, b) = (a.max(b), a.min(b));
    if a <= 0.0 {
        return 0.0;
    }
    // By the steeper side: `x + b·y > c` for x and y from -1 to 1.
    let (b, c) = (b / a, let_off / reach);
    let beyond = |v: f64| v.max(0.0).powi(2);
    match b < 1e-9 {
        true => ((1.0 - c) / 2.0).clamp(0.0, 1.0),
        false => {
            let area = beyond(1.0 + b - c) - beyond(1.0 - b - c) - beyond(b - 1.0 - c)
                + beyond(-1.0 - b - c);
            (area / (8.0 * b)).clamp(0.0, 1.0)
        }
    }
}

/// `v` turned and stretched, not moved, by `m`.
fn turned(m: &[[f64; 4]; 4], v: Vec3) -> Vec3 {
    [0, 1, 2].map(|r| m[0][r] * v[0] + m[1][r] * v[1] + m[2][r] * v[2])
}

impl Form {
    /// Whether it stops the ray from `start` along `way` before it has gone
    /// `until` times that. The surface the ray ends on is `own`: of a ball
    /// the outside where that is `true` and else the inside, and of a sheet
    /// all of it; it does not stop the ray itself.
    fn stops(&self, start: Vec3, way: Vec3, until: f64, own: Option<bool>) -> bool {
        let before = |t: f64| t > 0.0 && t < until;
        let at = |t: f64| [0, 1, 2].map(|c| start[c] + t * way[c]);
        match self {
            Form::Ball { radius, sweep } => {
                let Some(meets) = crate::sphere::meets(start, way, *radius) else {
                    return false;
                };
                [true, false].into_iter().zip(meets).any(|(outside, t)| {
                    own != Some(outside)
                        && before(t)
                        && sweep.as_ref().is_none_or(|sweep| sweep.holds(at(t)))
                })
            }
            Form::Sheet { size, corner } => {
                if own.is_some() || way[2] == 0.0 {
                    return false;
                }
                let t = -start[2] / way[2];
                let [x, y, _] = at(t);
                let corner = corner.clamp(0.0, size[0].min(size[1]) / 2.0);
                // How far past the straight part of each side it is.
                let past =
                    |v: f64, side: f64| ((v - side / 2.0).abs() - (side / 2.0 - corner)).max(0.0);
                before(t) && past(x, size[0]).hypot(past(y, size[1])) <= corner
            }
        }
    }
}

/// Writes what `caster` is into `h`, for its layer's identity
/// ([`crate::identity`]).
pub(crate) fn ident(h: &mut crate::identity::Hasher, caster: &Caster) {
    let Caster {
        from_world,
        form,
        opacity,
    } = caster;
    from_world.iter().flatten().for_each(|&x| h.f64(x));
    h.f64(*opacity);
    match form {
        Form::Ball { radius, sweep } => {
            h.text("ball");
            h.f64(*radius);
            h.option(sweep.as_ref(), Sweep::ident);
        }
        Form::Sheet { size, corner } => {
            h.text("sheet");
            [size[0], size[1], *corner].iter().for_each(|&x| h.f64(x));
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/shadow.rs"]
mod tests;
