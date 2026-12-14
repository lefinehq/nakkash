//! Particles: a system that sends out particles over time, drawn in place
//! of what the layer drew. It is worked out afresh at every frame, so any
//! frame draws alone: particle `i` is born when the running total of
//! `rate` from time 0 first passes `i` (at `i / rate` seconds for a rate
//! that holds), its random draws come from its index and the seed, and
//! where it is at an age has a closed form.
//!
//! Motion is in the layer's own px and seconds: a particle leaves the
//! producer at its speed, is pulled down by gravity, and slowed by
//! resistance (a drag in proportion to its velocity).
//!
//! A particle is drawn as a dot (soft, solid or a ring), a line, or a
//! star. A line is a streak along the particle's own path, from where it
//! was `streak` seconds before to where it is; its size does not count,
//! as in After Effects' CC Particle Systems II, which greys the sizes out
//! for lines. A star is a sparkle of four rays along the layer's axes.

use vello_cpu::kurbo::Point;

use crate::colour::{choice, number, rgb};
use crate::effect::{ParamValue, Space};
use crate::pixels::Pixels;
use crate::total::Total;

/// The point in `values[i]`.
fn point(values: &[ParamValue], i: usize) -> [f32; 2] {
    match values[i] {
        ParamValue::Point(p) => p,
        _ => unreachable!("`Effect::new` checks the parameter types"),
    }
}

/// The most particles one frame draws, which keeps a frame's cost bounded.
pub const MOST_PARTICLES: usize = 20_000;

/// How far back in time a `line` particle reaches by default, in seconds:
/// one frame at 24 frames a second, the motion CC Particle Systems II draws
/// a line along (m827's streaks).
pub const STREAK: f32 = 1.0 / 24.0;

/// How wide a `line` particle is, in px of the layer: the streaks CC
/// Particle Systems II draws are one pixel across at 100 % (m827's, two
/// pixels sharing about 1.2 px of full colour across their run).
pub const LINE_WIDTH: f32 = 1.0;

/// How far a `star`'s rays reach from its centre, in its sizes: m827's
/// stars of 4.7 px reach 9 to 10 px each way.
pub const STAR_REACH: f32 = 2.0;

/// How thick a `star`'s rays are at its centre, in its sizes: m827's are
/// two pixels across at 4.7 px.
pub const STAR_THICKNESS: f32 = 0.4;

/// What a particle is drawn as: the `shape` setting's choices, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    /// A soft dot, densest at its centre.
    Faded,
    /// A solid dot with a soft pixel at its edge.
    Disc,
    /// A ring a fifth of its radius thick.
    Bubble,
    /// A streak along its path over the last `streak` seconds,
    /// [`LINE_WIDTH`] wide, whatever its size.
    Line,
    /// Four rays along the layer's axes, [`STAR_REACH`] sizes long, thinning
    /// and fading to their tips.
    Star,
}

impl Shape {
    /// The shape of choice `choice`.
    fn of(choice: usize) -> Shape {
        match choice {
            0 => Shape::Faded,
            1 => Shape::Disc,
            2 => Shape::Bubble,
            3 => Shape::Line,
            _ => Shape::Star,
        }
    }
}

/// A random number from 0 to 1, the same for the same seed, particle and draw.
fn random(seed: u32, particle: u64, draw: u32) -> f32 {
    let mut h = u64::from(seed).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ particle.wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ u64::from(draw).wrapping_mul(0x1656_67B1_9E37_79F9);
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h = h.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    h ^= h >> 33;
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// Where a particle is after `age` seconds from `start` at `speed`, under
/// `gravity` (downwards) and `resistance` (per second).
fn flight(start: [f32; 2], speed: [f32; 2], gravity: f32, resistance: f32, age: f32) -> [f32; 2] {
    let pull = [0.0, gravity];
    match resistance > 1e-4 {
        true => {
            let k = resistance;
            let slow = (1.0 - (-k * age).exp()) / k;
            std::array::from_fn(|i| start[i] + speed[i] * slow + pull[i] / k * (age - slow))
        }
        false => std::array::from_fn(|i| start[i] + speed[i] * age + 0.5 * pull[i] * age * age),
    }
}

/// `particles`: `rate` particles a second from an ellipse of `radius-x` by
/// `radius-y` px around `position`, each living `longevity` seconds. The
/// births follow the running total of `rate` the space gives, or `rate`
/// held from time 0 without one, so a rate that drops leaves the
/// particles already born to live out their time. They
/// fly out at `velocity` px a second, every way (`explosive`) or towards
/// `direction` (degrees clockwise from up, spread by `extra`), under
/// `gravity` and `resistance`. Each grows from `birth-size` to `death-size`
/// px across, varied by `size-variation`, turns from `birth-color` to
/// `death-color`, and shows at up to `max-opacity` as `opacity-map` says.
/// A `line` reaches back along its path `streak` seconds.
pub(crate) fn particles(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let [rate, longevity] = [number(values, 0), number(values, 1)];
    let position = point(values, 2);
    let [
        radius_x,
        radius_y,
        velocity,
        gravity,
        resistance,
        direction,
        extra,
    ] = std::array::from_fn(|i| number(values, 3 + i));
    let [birth_size, death_size, variation, max_opacity] =
        std::array::from_fn(|i| number(values, 10 + i));
    let (birth_color, death_color) = (rgb(values, 14), rgb(values, 15));
    let seed = number(values, 16).max(0.0) as u32;
    let streak = number(values, 17).max(0.0);
    let (animation, shape, fade, transfer) = (
        choice(values, 18),
        Shape::of(choice(values, 19)),
        choice(values, 20),
        choice(values, 21),
    );
    let mut out = Pixels::transparent(pixels.width(), pixels.height());
    let now = space.time as f32;
    let held;
    let births = match space.total(0) {
        Some(total) => total,
        None => {
            held = Total::constant(rate);
            &held
        }
    };
    if longevity > 0.0 && now >= 0.0 {
        // Those born before `now - longevity` have died.
        let first = births.at(now - longevity).ceil().max(0.0) as u64;
        let last = births.at(now).floor().max(0.0) as u64;
        // Past the cap, the oldest are left out.
        let first = first.max((last + 1).saturating_sub(MOST_PARTICLES as u64));
        let [a, b, c, d, ..] = space.transform.as_coeffs();
        let scale = ((a * d - b * c).abs().sqrt()) as f32;
        // The layer's axes on the grid, one px of the layer long, which a
        // star's rays follow.
        let axes = [[a as f32, b as f32], [c as f32, d as f32]];
        let on_grid = |at: [f32; 2]| {
            let p = space.transform * Point::new(f64::from(at[0]), f64::from(at[1]));
            [p.x as f32, p.y as f32]
        };
        for i in first..=last {
            // The total never falls, so once one is never born, none after it is.
            let Some(born) = births.passes(i as f32) else {
                break;
            };
            let age = now - born;
            if !(0.0..longevity).contains(&age) {
                continue;
            }
            let life = age / longevity;
            let draw = |n: u32| random(seed, i, n);
            // A start within the producer's ellipse.
            let (turn, reach) = (draw(0) * std::f32::consts::TAU, draw(1).sqrt());
            let start = [
                position[0] + turn.cos() * reach * radius_x,
                position[1] + turn.sin() * reach * radius_y,
            ];
            let heading = match animation {
                // Every way.
                0 => draw(2) * std::f32::consts::TAU,
                // Towards the direction, spread by `extra`.
                _ => {
                    (direction + (draw(2) - 0.5) * extra * 180.0).to_radians()
                        - std::f32::consts::FRAC_PI_2
                }
            };
            let speed = velocity * (1.0 + (draw(3) - 0.5) * extra.min(2.0));
            let speed = [heading.cos() * speed, heading.sin() * speed];
            let at = |age: f32| flight(start, speed, gravity, resistance, age);
            let size = (birth_size + (death_size - birth_size) * life)
                * (1.0 + (draw(4) - 0.5) * 2.0 * variation);
            let opacity = max_opacity
                * match fade {
                    // Fade out.
                    0 => 1.0 - life,
                    // Constant.
                    1 => 1.0,
                    // Fade out sharp: holds, then drops in the last fifth.
                    2 => ((1.0 - life) * 5.0).min(1.0),
                    // Fade in.
                    3 => life,
                    // Fade in and out.
                    _ => 1.0 - (2.0 * life - 1.0).abs(),
                };
            let color: [f32; 3] =
                std::array::from_fn(|c| birth_color[c] + (death_color[c] - birth_color[c]) * life);
            let paint = Paint {
                color,
                opacity: opacity.clamp(0.0, 1.0),
                transfer,
            };
            let centre = on_grid(at(age));
            match shape {
                // Back along its path, no further than its birth.
                Shape::Line => streak_line(
                    &mut out,
                    [on_grid(at((age - streak).max(0.0))), centre],
                    LINE_WIDTH * scale,
                    paint,
                ),
                Shape::Star => star(&mut out, centre, size.max(0.0), (axes, scale), paint),
                dot => splat(&mut out, centre, (size * scale / 2.0).max(0.35), dot, paint),
            }
        }
    }
    *pixels = out;
}

/// How a particle is laid on: its straight colour, its opacity, and the
/// `transfer`, over (0), screen (1) or add (2).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Paint {
    pub(crate) color: [f32; 3],
    pub(crate) opacity: f32,
    pub(crate) transfer: usize,
}

impl Paint {
    /// Lays the paint on `p` at `cover`, a share of the pixel.
    fn lay(&self, p: &mut [f32; 4], cover: f32) {
        let a = cover * self.opacity;
        if a <= 0.0 {
            return;
        }
        let src = [self.color[0] * a, self.color[1] * a, self.color[2] * a, a];
        *p = match self.transfer {
            1 => std::array::from_fn(|c| p[c] + src[c] - p[c] * src[c]),
            2 => std::array::from_fn(|c| (p[c] + src[c]).min(1.0)),
            _ => std::array::from_fn(|c| src[c] + p[c] * (1.0 - a)),
        };
    }
}

/// Lays `cover(x, y)` of `paint` on the pixels whose centres lie within
/// `[x0, x1) × [y0, y1)` of the grid, clipped to the frame. `cover` gets
/// the pixel's centre.
pub(crate) fn cover_box(
    out: &mut Pixels,
    [x0, y0, x1, y1]: [f32; 4],
    paint: Paint,
    cover: impl Fn(f32, f32) -> f32,
) {
    if paint.opacity <= 0.0 {
        return;
    }
    let (width, height) = (i64::from(out.width()), i64::from(out.height()));
    let (x0, x1) = (x0.floor() as i64, x1.ceil() as i64);
    let (y0, y1) = (y0.floor() as i64, y1.ceil() as i64);
    let data = out.data_mut();
    for y in y0.max(0)..y1.min(height) {
        for x in x0.max(0)..x1.min(width) {
            let c = cover(x as f32 + 0.5, y as f32 + 0.5);
            if c > 0.0 {
                paint.lay(&mut data[(y * width + x) as usize], c);
            }
        }
    }
}

/// Draws one dot of `radius` px at `centre`: a soft dot ([`Shape::Faded`]),
/// a solid one ([`Shape::Disc`]), or a ring ([`Shape::Bubble`]).
fn splat(out: &mut Pixels, centre: [f32; 2], radius: f32, shape: Shape, paint: Paint) {
    let reach = radius + 1.0;
    let bounds = [
        centre[0] - reach,
        centre[1] - reach,
        centre[0] + reach,
        centre[1] + reach,
    ];
    cover_box(out, bounds, paint, |x, y| {
        let d = ((x - centre[0]).powi(2) + (y - centre[1]).powi(2)).sqrt();
        match shape {
            Shape::Faded => {
                let t = (1.0 - d / radius).max(0.0);
                t * t
            }
            Shape::Disc => (radius - d + 0.5).clamp(0.0, 1.0),
            _ => (radius * 0.1 + 0.5 - (d - radius * 0.9).abs()).clamp(0.0, 1.0),
        }
    });
}

/// How much of a pixel `d` px from a stroke's middle line a stroke `width`
/// px wide covers: a box one pixel wide slid across it, so a stroke of 1 px
/// on a pixel's centre fills it, and a thinner one fills its share at most.
fn across(d: f32, width: f32) -> f32 {
    (width / 2.0 + 0.5 - d).clamp(0.0, width.min(1.0))
}

/// Draws a streak from `ends[0]` to `ends[1]`, `width` px wide with round
/// ends; one of no length is a dot `width` across.
fn streak_line(out: &mut Pixels, [from, to]: [[f32; 2]; 2], width: f32, paint: Paint) {
    let reach = width / 2.0 + 1.0;
    let bounds = [
        from[0].min(to[0]) - reach,
        from[1].min(to[1]) - reach,
        from[0].max(to[0]) + reach,
        from[1].max(to[1]) + reach,
    ];
    let run = [to[0] - from[0], to[1] - from[1]];
    let long = run[0] * run[0] + run[1] * run[1];
    cover_box(out, bounds, paint, |x, y| {
        let off = [x - from[0], y - from[1]];
        // The nearest point of the segment.
        let t = match long > 0.0 {
            true => ((off[0] * run[0] + off[1] * run[1]) / long).clamp(0.0, 1.0),
            false => 0.0,
        };
        across((off[0] - run[0] * t).hypot(off[1] - run[1] * t), width)
    });
}

/// Draws a star `size` px of the layer at `centre`: four rays along the
/// layer's `axes` (each one px of the layer on the grid, `scale` px across
/// on average), reaching
/// [`STAR_REACH`] sizes from the centre, [`STAR_THICKNESS`] sizes thick
/// there, each thinning and fading to its tip as `1 - (d / reach)²`.
fn star(
    out: &mut Pixels,
    centre: [f32; 2],
    size: f32,
    (axes, scale): ([[f32; 2]; 2], f32),
    paint: Paint,
) {
    // Each ray on the grid: its unit direction and its reach in px.
    let rays = axes.map(|axis| {
        let long = axis[0].hypot(axis[1]);
        match long > 0.0 {
            true => ([axis[0] / long, axis[1] / long], STAR_REACH * size * long),
            false => ([0.0, 0.0], 0.0),
        }
    });
    let thickness = STAR_THICKNESS * size * scale;
    let reach = rays[0].1.max(rays[1].1) + 1.0;
    let bounds = [
        centre[0] - reach,
        centre[1] - reach,
        centre[0] + reach,
        centre[1] + reach,
    ];
    cover_box(out, bounds, paint, |x, y| {
        let off = [x - centre[0], y - centre[1]];
        rays.iter()
            .map(|&(dir, reach)| {
                if reach <= 0.0 {
                    return 0.0;
                }
                let along = (off[0] * dir[0] + off[1] * dir[1]).abs();
                let aside = (off[0] * dir[1] - off[1] * dir[0]).abs();
                let left = (1.0 - (along / reach).powi(2)).max(0.0);
                across(aside, thickness * left.sqrt()) * left
            })
            .fold(0.0, f32::max)
    });
}

#[cfg(test)]
#[path = "../tests/unit/particles.rs"]
mod tests;
