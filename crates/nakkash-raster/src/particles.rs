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
//! as in CC Particle Systems II, which greys the sizes out
//! for lines. A star is a sparkle of four rays along the layer's axes.

use vello_cpu::kurbo::{Affine, Point};

use crate::colour::{choice, number, rgb};
use crate::effect::{ParamValue, Space};
use crate::pixels::Pixels;
use crate::total::Total;

/// The point in `values[i]`.
/// How fast a `vortex` particle rises, as a share of `velocity`, read off
/// m563's comets
/// ([D328](https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D328-light-burst-keeps-only-its-rays.md)).
const VORTEX_RISE: f32 = 0.8;

fn point(values: &[ParamValue], i: usize) -> [f32; 2] {
    match values[i] {
        ParamValue::Point(p) => p,
        _ => unreachable!("`Effect::new` checks the parameter types"),
    }
}

/// The most particles one frame draws, which bounds per-particle iteration
/// and memory even for tiny or zero-sized particles.
pub const MOST_PARTICLES: usize = 200_000;

/// The most total unclipped grid-space particle bounding-box area one frame
/// draws, measured as a multiple of the frame grid's area. Evaluating boxes
/// against the grid area keeps the cap invariant under uniform supersampling
/// and translation.
pub const MOST_OVERDRAW: f64 = 20.0;

/// The share of `grid_area` covered by an unclipped axis-aligned box `w × h`,
/// clamped to at most `1.0` per particle.
fn overdraw_share(w: f64, h: f64, grid_area: f64) -> f64 {
    if !(w > 0.0 && h > 0.0) {
        return 0.0;
    }
    let area = w * h;
    if area.is_finite() {
        (area / grid_area).min(1.0)
    } else {
        1.0
    }
}

/// Evaluates a 2D particle's opacity at normalized `life` in `0..1`.
fn particle_opacity(max_opacity: f32, fade: usize, life: f32) -> f32 {
    (max_opacity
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
        })
    .clamp(0.0, 1.0)
}

/// Evaluates a 2D particle's diameter in layer px at normalized `life`.
fn particle_size(birth_size: f32, death_size: f32, variation: f32, life: f32, draw4: f32) -> f32 {
    ((birth_size + (death_size - birth_size) * life) * (1.0 + (draw4 - 0.5) * 2.0 * variation))
        .max(0.0)
}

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
    /// Elongated polygon aligned with the particle's instantaneous velocity.
    MotionPolygon,
    /// Tumbling triangle.
    TriPolygon,
    /// Tumbling square.
    QuadPolygon,
    /// Shaded tumbling square representing a 3D cube face.
    Cube,
    /// Convex glossy lens disc.
    LensConvex,
    /// Concave rim-bright lens disc.
    LensConcave,
}

impl Shape {
    /// The shape of choice `choice`.
    fn of(choice: usize) -> Shape {
        match choice {
            0 => Shape::Faded,
            1 => Shape::Disc,
            2 => Shape::Bubble,
            3 => Shape::Line,
            4 => Shape::Star,
            5 => Shape::MotionPolygon,
            6 => Shape::TriPolygon,
            7 => Shape::QuadPolygon,
            8 => Shape::Cube,
            9 => Shape::LensConvex,
            _ => Shape::LensConcave,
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
    let _inherit_velocity = number(values, 18);
    let (animation, shape, fade, transfer) = (
        choice(values, 19),
        Shape::of(choice(values, 20)),
        choice(values, 21),
        choice(values, 22),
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
    let last_raw = births.at(now);
    if longevity > 0.0 && now >= 0.0 && last_raw.is_finite() && last_raw >= 0.0 {
        // Those born before `now - longevity` have died.
        let first = births.at(now - longevity).ceil().max(0.0) as u64;
        let last = last_raw.floor() as u64;
        // Past the particle or overdraw cap, the oldest are left out.
        let first = first.max(last.saturating_sub((MOST_PARTICLES - 1) as u64));
        let [a, b, c, d, ..] = space.transform.as_coeffs();
        let scale = ((a * d - b * c).abs().sqrt()) as f32;
        // The layer's axes on the grid, one px of the layer long, which a
        // star's rays follow.
        let axes = [[a as f32, b as f32], [c as f32, d as f32]];
        let grid_area = (f64::from(pixels.width()) * f64::from(pixels.height())).max(1.0);
        let axis_reach = f64::from(
            axes[0][0]
                .hypot(axes[0][1])
                .max(axes[1][0].hypot(axes[1][1])),
        );
        let on_grid = |at: [f32; 2]| {
            let p = space.transform * Point::new(f64::from(at[0]), f64::from(at[1]));
            [p.x as f32, p.y as f32]
        };
        let motion = |i: u64| {
            let draw = |n: u32| random(seed, i, n);
            // A start within the producer's ellipse.
            let (turn, reach) = (draw(0) * std::f32::consts::TAU, draw(1).sqrt());
            let start = [
                position[0] + turn.cos() * reach * radius_x,
                position[1] + turn.sin() * reach * radius_y,
            ];
            let heading = match animation {
                // Explosive: every way.
                0 => draw(2) * std::f32::consts::TAU,
                // Direction: towards `direction`, spread by `extra`.
                1 => {
                    (direction + (draw(2) - 0.5) * extra * 180.0).to_radians()
                        - std::f32::consts::FRAC_PI_2
                }
                // Twirl: tangential spiral outward from the producer's birth angle.
                2 => turn + std::f32::consts::FRAC_PI_2 + (draw(2) - 0.5) * 0.6,
                // Twirly: swirling outward with tighter spread.
                3 => turn + std::f32::consts::FRAC_PI_2 * 0.75 + (draw(2) - 0.5) * 0.9,
                // Vortex: the swirl `extra` adds to its rise, below.
                4 => turn + std::f32::consts::FRAC_PI_2 + (draw(2) - 0.5) * 0.35,
                // Fire: rising flame cone upwards.
                5 => -std::f32::consts::FRAC_PI_2 + (draw(2) - 0.5) * extra.clamp(0.1, 2.0) * 0.5,
                // Jet sideways: perpendicular to `direction`, alternating both ways.
                _ => {
                    let side = if draw(5) < 0.5 { 90.0 } else { -90.0 };
                    (direction + side + (draw(2) - 0.5) * extra.clamp(0.0, 2.0) * 45.0).to_radians()
                        - std::f32::consts::FRAC_PI_2
                }
            };
            let mag = velocity * (1.0 + (draw(3) - 0.5) * extra.min(2.0));
            let speed = match animation {
                4 => [
                    heading.cos() * velocity * extra,
                    heading.sin() * velocity * extra - velocity * VORTEX_RISE,
                ],
                _ => [heading.cos() * mag, heading.sin() * mag],
            };
            (start, speed)
        };
        let pos_at = |start: [f32; 2], speed: [f32; 2], t: f32| {
            let mut pos = flight(start, speed, gravity, resistance, t);
            // Twirly (3) and Vortex (4) continuously swirl around the producer.
            if animation == 3 || animation == 4 {
                let omega = if animation == 4 {
                    (extra.abs() * 2.5).min(12.0)
                } else {
                    (extra.abs().max(0.25) * 1.5).min(8.0)
                };
                let theta = omega * t;
                let (s, c) = theta.sin_cos();
                let rx = pos[0] - position[0];
                let ry = pos[1] - position[1];
                pos = [position[0] + rx * c - ry * s, position[1] + rx * s + ry * c];
            }
            pos
        };
        // Pass 1: walk newest to oldest to keep as many particles as fit in `MOST_OVERDRAW`.
        let mut used_overdraw = 0.0_f64;
        let mut start_i: Option<u64> = None;
        for i in (first..=last).rev() {
            let Some(born) = births.passes(i as f32) else {
                continue;
            };
            let age = now - born;
            if !(0.0..longevity).contains(&age) {
                continue;
            }
            let life = age / longevity;
            let opacity = particle_opacity(max_opacity, fade, life);
            let cost = if opacity <= 0.0 {
                0.0
            } else {
                match shape {
                    Shape::Line => {
                        let (p_start, p_speed) = motion(i);
                        let to = pos_at(p_start, p_speed, age);
                        let from = pos_at(p_start, p_speed, (age - streak).max(0.0));
                        let dlx = f64::from(to[0] - from[0]);
                        let dly = f64::from(to[1] - from[1]);
                        let dgx = (a * dlx + c * dly).abs();
                        let dgy = (b * dlx + d * dly).abs();
                        let lw = f64::from(LINE_WIDTH) * f64::from(scale);
                        overdraw_share(dgx + lw, dgy + lw, grid_area)
                    }
                    Shape::Star => {
                        let size = particle_size(
                            birth_size,
                            death_size,
                            variation,
                            life,
                            random(seed, i, 4),
                        );
                        let side = 2.0 * f64::from(STAR_REACH) * f64::from(size) * axis_reach;
                        overdraw_share(side, side, grid_area)
                    }
                    Shape::MotionPolygon => {
                        let size = particle_size(
                            birth_size,
                            death_size,
                            variation,
                            life,
                            random(seed, i, 4),
                        );
                        let side = 1.5 * f64::from(size) * f64::from(scale);
                        overdraw_share(side, side, grid_area)
                    }
                    _ => {
                        let size = particle_size(
                            birth_size,
                            death_size,
                            variation,
                            life,
                            random(seed, i, 4),
                        );
                        let side = f64::from(size) * f64::from(scale);
                        overdraw_share(side, side, grid_area)
                    }
                }
            };
            if used_overdraw + cost > MOST_OVERDRAW {
                break;
            }
            used_overdraw += cost;
            start_i = Some(i);
        }
        // Pass 2: draw oldest to newest.
        if let Some(start_i) = start_i {
            for i in start_i..=last {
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
                let (start, speed) = motion(i);
                let at = |t: f32| pos_at(start, speed, t);
                let size = particle_size(birth_size, death_size, variation, life, draw(4));
                let radius = size * scale / 2.0;
                let opacity = particle_opacity(max_opacity, fade, life);
                let color: [f32; 3] = std::array::from_fn(|c| {
                    birth_color[c] + (death_color[c] - birth_color[c]) * life
                });
                let paint = Paint {
                    color,
                    opacity,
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
                    Shape::Star => star(&mut out, centre, size, (axes, scale), paint),
                    Shape::MotionPolygon => {
                        let prev = on_grid(at((age - 0.01).max(0.0)));
                        let ang = (centre[1] - prev[1]).atan2(centre[0] - prev[0]);
                        regular_polygon(&mut out, centre, radius, 3, ang, 1.5, paint);
                    }
                    Shape::TriPolygon => {
                        let ang = draw(6) * std::f32::consts::TAU + (draw(7) - 0.5) * 6.0 * age;
                        regular_polygon(&mut out, centre, radius, 3, ang, 1.0, paint);
                    }
                    Shape::QuadPolygon | Shape::Cube => {
                        let ang = draw(6) * std::f32::consts::TAU + (draw(7) - 0.5) * 6.0 * age;
                        regular_polygon(&mut out, centre, radius, 4, ang, 1.0, paint);
                    }
                    dot => splat(&mut out, centre, radius, dot, paint),
                }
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

/// Sub-samples along each axis inside the overlap of a pixel and a small
/// particle's support box ([`integrate_box`]).
const SUB_SAMPLES: usize = 4;

/// Grid-pixel radius below which particle splats integrate over each pixel
/// square instead of point-sampling pixel centres.
const SMALL_RADIUS: f32 = 4.0;

/// Integrates `density(x, y, step)` over `[x, x + 1] × [y, y + 1]` for every
/// pixel overlapped by the particle's support `[bx0, by0, bx1, by1]`, laying
/// the resulting coverage of `paint` onto `out`.
///
/// Sample points lie inside the intersection of each pixel square and
/// `[bx0, by0, bx1, by1]`, weighted by that intersection's area, so tiny
/// sub-pixel particles conserve area without needing a fixed grid-pixel
/// size floor. `step` is the longer sub-cell side for edge anti-aliasing.
fn integrate_box(
    out: &mut Pixels,
    [bx0, by0, bx1, by1]: [f32; 4],
    paint: Paint,
    density: impl Fn(f32, f32, f32) -> f32,
) {
    if paint.opacity <= 0.0
        || !bx0.is_finite()
        || !by0.is_finite()
        || !bx1.is_finite()
        || !by1.is_finite()
        || bx1 <= bx0
        || by1 <= by0
    {
        return;
    }
    let (width, height) = (i64::from(out.width()), i64::from(out.height()));
    let x0 = (bx0.floor() as i64).max(0);
    let x1 = (bx1.ceil() as i64).min(width);
    let y0 = (by0.floor() as i64).max(0);
    let y1 = (by1.ceil() as i64).min(height);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    const INV_N: f32 = 1.0 / SUB_SAMPLES as f32;
    const INV_N2: f32 = 1.0 / (SUB_SAMPLES * SUB_SAMPLES) as f32;
    let data = out.data_mut();
    for y in y0..y1 {
        let py0 = (y as f32).max(by0);
        let py1 = (y as f32 + 1.0).min(by1);
        let ph = py1 - py0;
        if ph <= 0.0 {
            continue;
        }
        let step_y = ph * INV_N;
        let row = (y * width) as usize;
        for x in x0..x1 {
            let px0 = (x as f32).max(bx0);
            let px1 = (x as f32 + 1.0).min(bx1);
            let pw = px1 - px0;
            if pw <= 0.0 {
                continue;
            }
            let step_x = pw * INV_N;
            let step = step_x.max(step_y);
            let mut sum = 0.0_f32;
            for sy in 0..SUB_SAMPLES {
                let fy = py0 + (sy as f32 + 0.5) * step_y;
                for sx in 0..SUB_SAMPLES {
                    let fx = px0 + (sx as f32 + 0.5) * step_x;
                    sum += density(fx, fy, step);
                }
            }
            let c = (sum * INV_N2 * pw * ph).min(1.0);
            if c > 0.0 {
                paint.lay(&mut data[row + x as usize], c);
            }
        }
    }
}

/// Draws one dot of `radius` px at `centre`: a soft dot ([`Shape::Faded`]),
/// a solid one ([`Shape::Disc`]), a lens, or a ring ([`Shape::Bubble`]).
fn splat(out: &mut Pixels, centre: [f32; 2], radius: f32, shape: Shape, paint: Paint) {
    if !(radius > 0.0 && radius.is_finite() && centre[0].is_finite() && centre[1].is_finite()) {
        return;
    }
    if radius < SMALL_RADIUS {
        let bounds = [
            centre[0] - radius,
            centre[1] - radius,
            centre[0] + radius,
            centre[1] + radius,
        ];
        integrate_box(out, bounds, paint, |x, y, step| {
            let d = (x - centre[0]).hypot(y - centre[1]);
            match shape {
                Shape::Faded => {
                    let t = (1.0 - d / radius).max(0.0);
                    t * t
                }
                Shape::Disc => ((radius - d) / step + 0.5).clamp(0.0, 1.0),
                Shape::LensConvex => {
                    let edge = ((radius - d) / step + 0.5).clamp(0.0, 1.0);
                    let norm = (d / radius).min(1.0);
                    edge * (0.55 + 0.45 * (1.0 - norm * norm).sqrt())
                }
                Shape::LensConcave => {
                    let edge = ((radius - d) / step + 0.5).clamp(0.0, 1.0);
                    let norm = (d / radius).min(1.0);
                    edge * (0.25 + 0.75 * norm * norm)
                }
                _ => across_step((d - radius * 0.9).abs(), radius * 0.2, step),
            }
        });
        return;
    }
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
            Shape::LensConvex => {
                let edge = (radius - d + 0.5).clamp(0.0, 1.0);
                let norm = (d / radius.max(1e-3)).clamp(0.0, 1.0);
                edge * (0.55 + 0.45 * (1.0 - norm * norm).sqrt())
            }
            Shape::LensConcave => {
                let edge = (radius - d + 0.5).clamp(0.0, 1.0);
                let norm = (d / radius.max(1e-3)).clamp(0.0, 1.0);
                edge * (0.25 + 0.75 * norm * norm)
            }
            _ => across((d - radius * 0.9).abs(), radius * 0.2),
        }
    });
}

/// Draws a regular `sides`-gon of `radius` px at `centre`, rotated by `angle`
/// and stretched by `elongation` along its forward axis.
fn regular_polygon(
    out: &mut Pixels,
    centre: [f32; 2],
    radius: f32,
    sides: usize,
    angle: f32,
    elongation: f32,
    paint: Paint,
) {
    if !(radius > 0.0 && radius.is_finite() && centre[0].is_finite() && centre[1].is_finite()) {
        return;
    }
    let bound = radius * elongation.max(1.0);
    let (sin, cos) = angle.sin_cos();
    let step = std::f32::consts::TAU / sides as f32;
    let apothem = radius * (step * 0.5).cos();
    let signed_dist = |x: f32, y: f32| {
        let dx = x - centre[0];
        let dy = y - centre[1];
        let lx = (dx * cos + dy * sin) / elongation;
        let ly = -dx * sin + dy * cos;
        let mut max_d = f32::NEG_INFINITY;
        for s in 0..sides {
            let a = s as f32 * step;
            let d = lx * a.cos() + ly * a.sin() - apothem;
            if d > max_d {
                max_d = d;
            }
        }
        max_d
    };
    if bound < SMALL_RADIUS {
        let bounds = [
            centre[0] - bound,
            centre[1] - bound,
            centre[0] + bound,
            centre[1] + bound,
        ];
        integrate_box(out, bounds, paint, |x, y, cell| {
            (-signed_dist(x, y) / cell + 0.5).clamp(0.0, 1.0)
        });
        return;
    }
    let reach = bound + 1.0;
    let bounds = [
        centre[0] - reach,
        centre[1] - reach,
        centre[0] + reach,
        centre[1] + reach,
    ];
    cover_box(out, bounds, paint, |x, y| {
        (0.5 - signed_dist(x, y)).clamp(0.0, 1.0)
    });
}

/// How much of a pixel `d` px from a stroke's middle line a stroke `width`
/// px wide covers: a box one pixel wide slid across it, so a stroke of 1 px
/// on a pixel's centre fills it, and a thinner one fills its share at most.
fn across(d: f32, width: f32) -> f32 {
    (width / 2.0 + 0.5 - d).clamp(0.0, width.min(1.0))
}

/// Coverage of a 1D strip `width` wide at distance `d` from its centre,
/// averaged over a sample cell `step` wide (identical to [`across`] when
/// `step == 1.0`).
fn across_step(d: f32, width: f32, step: f32) -> f32 {
    if width <= 0.0 || step <= 0.0 {
        return 0.0;
    }
    (width * 0.5 + step * 0.5 - d).clamp(0.0, width.min(step)) / step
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

/// 3D ballistic motion under `pull` and linear drag `resistance`.
fn flight_3d(
    start: [f32; 3],
    speed: [f32; 3],
    pull: [f32; 3],
    resistance: f32,
    age: f32,
) -> [f32; 3] {
    if resistance > 1e-4 {
        let k = resistance;
        let slow = (1.0 - (-k * age).exp()) / k;
        std::array::from_fn(|i| start[i] + speed[i] * slow + pull[i] / k * (age - slow))
    } else {
        std::array::from_fn(|i| start[i] + speed[i] * age + 0.5 * pull[i] * age * age)
    }
}

/// Rotates a 3D point by camera Euler angles `(rx, ry, rz)` in radians.
fn rotate_3d([x, y, z]: [f32; 3], rx: f32, ry: f32, rz: f32) -> [f32; 3] {
    let (sx, cx) = rx.sin_cos();
    let (y1, z1) = (y * cx - z * sx, y * sx + z * cx);
    let (sy, cy) = ry.sin_cos();
    let (x2, z2) = (x * cy + z1 * sy, -x * sy + z1 * cy);
    let (sz, cz) = rz.sin_cos();
    [x2 * cz - y1 * sz, x2 * sz + y1 * cz, z2]
}

/// Draws a rotated, tumble-foreshortened regular polygon (3 = triangle, 4 = quad).
fn polygon_splat(
    out: &mut Pixels,
    centre: [f32; 2],
    radius: f32,
    angle: f32,
    tilt: f32,
    sides: u8,
    paint: Paint,
) {
    if !(radius > 0.0
        && radius.is_finite()
        && centre[0].is_finite()
        && centre[1].is_finite()
        && paint.opacity > 0.0)
    {
        return;
    }
    let squash = tilt.cos().abs().max(0.15);
    let (sin_a, cos_a) = angle.sin_cos();
    if radius < SMALL_RADIUS {
        let bounds = [
            centre[0] - radius,
            centre[1] - radius,
            centre[0] + radius,
            centre[1] + radius,
        ];
        integrate_box(out, bounds, paint, |x, y, cell| {
            let dx = x - centre[0];
            let dy = y - centre[1];
            let lx = (dx * cos_a + dy * sin_a) / radius;
            let ly = (-dx * sin_a + dy * cos_a) / (radius * squash);
            if sides == 3 {
                let edge = (0.5 - ly)
                    .min(0.5 - (0.866_025_4 * lx - 0.5 * ly))
                    .min(0.5 - (-0.866_025_4 * lx - 0.5 * ly));
                (edge * radius * squash / cell + 0.5).clamp(0.0, 1.0)
            } else {
                let ex = (1.0 - lx.abs()) * radius;
                let ey = (1.0 - ly.abs()) * radius * squash;
                (ex.min(ey) / cell + 0.5).clamp(0.0, 1.0)
            }
        });
        return;
    }
    let reach = radius + 1.0;
    let bounds = [
        centre[0] - reach,
        centre[1] - reach,
        centre[0] + reach,
        centre[1] + reach,
    ];
    cover_box(out, bounds, paint, |x, y| {
        let dx = x - centre[0];
        let dy = y - centre[1];
        let lx = (dx * cos_a + dy * sin_a) / radius;
        let ly = (-dx * sin_a + dy * cos_a) / (radius * squash);
        if sides == 3 {
            // Equilateral triangle inscribed in unit circle.
            let inside = ly <= 0.5
                && (0.866_025_4 * lx - 0.5 * ly) <= 0.5
                && (-0.866_025_4 * lx - 0.5 * ly) <= 0.5;
            if inside { 1.0 } else { 0.0 }
        } else {
            let edge = 1.0 - lx.abs().max(ly.abs());
            (edge * radius + 0.5).clamp(0.0, 1.0)
        }
    });
}

/// A texture layer's drawing and where its box lies on it: `to` takes a
/// point of the unit square, `(0, 0)` to `(1, 1)` across the box, to the
/// drawing's pixels.
pub(crate) struct Texture<'a> {
    pub(crate) pixels: &'a Pixels,
    pub(crate) to: Affine,
}

impl<'a> Texture<'a> {
    /// The texture `input` reads, laid as `space` lays the reading layer: its
    /// box is where the drawing has it on the frame's grid, moved by where
    /// the drawing starts. A drawing without a box is the texture whole.
    pub(crate) fn of(input: &'a crate::effect::Input, space: &Space) -> Texture<'a> {
        let pixels = input.pixels();
        let to = match input.bounds {
            Some(b) => {
                Affine::translate((-input.origin[0], -input.origin[1]))
                    * space.transform
                    * Affine::new([b.width(), 0.0, 0.0, b.height(), b.x0, b.y0])
            }
            None => {
                Affine::scale_non_uniform(f64::from(pixels.width()), f64::from(pixels.height()))
            }
        };
        Texture { pixels, to }
    }
}

/// Draws a rotated textured quad sampling `tex`, tinted by `paint`.
fn textured_quad_splat(
    out: &mut Pixels,
    centre: [f32; 2],
    radius: f32,
    angle: f32,
    tilt: f32,
    tex: &Texture<'_>,
    paint: Paint,
) {
    if !(radius > 0.0
        && radius.is_finite()
        && centre[0].is_finite()
        && centre[1].is_finite()
        && paint.opacity > 0.0)
    {
        return;
    }
    let squash = tilt.cos().abs().max(0.15);
    let (sin_a, cos_a) = angle.sin_cos();
    let (width, height) = (i64::from(out.width()), i64::from(out.height()));
    if radius < SMALL_RADIUS {
        let (bx0, bx1) = (centre[0] - radius, centre[0] + radius);
        let (by0, by1) = (centre[1] - radius, centre[1] + radius);
        let x0 = (bx0.floor() as i64).max(0);
        let x1 = (bx1.ceil() as i64).min(width);
        let y0 = (by0.floor() as i64).max(0);
        let y1 = (by1.ceil() as i64).min(height);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        const INV_N: f32 = 1.0 / SUB_SAMPLES as f32;
        const INV_N2: f32 = 1.0 / (SUB_SAMPLES * SUB_SAMPLES) as f32;
        let data = out.data_mut();
        for y in y0..y1 {
            let py0 = (y as f32).max(by0);
            let py1 = (y as f32 + 1.0).min(by1);
            let ph = py1 - py0;
            if ph <= 0.0 {
                continue;
            }
            let step_y = ph * INV_N;
            let row = (y * width) as usize;
            for x in x0..x1 {
                let px0 = (x as f32).max(bx0);
                let px1 = (x as f32 + 1.0).min(bx1);
                let pw = px1 - px0;
                if pw <= 0.0 {
                    continue;
                }
                let step_x = pw * INV_N;
                let (mut sum_r, mut sum_g, mut sum_b, mut sum_a) =
                    (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
                for sy in 0..SUB_SAMPLES {
                    let fy = py0 + (sy as f32 + 0.5) * step_y;
                    let dy = fy - centre[1];
                    for sx in 0..SUB_SAMPLES {
                        let fx = px0 + (sx as f32 + 0.5) * step_x;
                        let dx = fx - centre[0];
                        let u = 0.5 + 0.5 * (dx * cos_a + dy * sin_a) / radius;
                        let v = 0.5 + 0.5 * (-dx * sin_a + dy * cos_a) / (radius * squash);
                        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                            continue;
                        }
                        let at = tex.to * Point::new(f64::from(u), f64::from(v));
                        let s = tex.pixels.sample(at.x, at.y);
                        let sa = s[3].clamp(0.0, 1.0);
                        if sa <= 0.0 {
                            continue;
                        }
                        sum_r += (s[0] / sa).clamp(0.0, 1.0) * paint.color[0] * sa;
                        sum_g += (s[1] / sa).clamp(0.0, 1.0) * paint.color[1] * sa;
                        sum_b += (s[2] / sa).clamp(0.0, 1.0) * paint.color[2] * sa;
                        sum_a += sa;
                    }
                }
                let cov = (sum_a * INV_N2 * pw * ph).min(1.0);
                if cov > 0.0 && sum_a > 0.0 {
                    let tinted = Paint {
                        color: [sum_r / sum_a, sum_g / sum_a, sum_b / sum_a],
                        opacity: paint.opacity,
                        transfer: paint.transfer,
                    };
                    tinted.lay(&mut data[row + x as usize], cov);
                }
            }
        }
        return;
    }
    let reach = radius + 1.0;
    let x0 = (centre[0] - reach).floor() as i64;
    let x1 = (centre[0] + reach).ceil() as i64;
    let y0 = (centre[1] - reach).floor() as i64;
    let y1 = (centre[1] + reach).ceil() as i64;
    let data = out.data_mut();
    for y in y0.max(0)..y1.min(height) {
        for x in x0.max(0)..x1.min(width) {
            let dx = x as f32 + 0.5 - centre[0];
            let dy = y as f32 + 0.5 - centre[1];
            let u = 0.5 + 0.5 * (dx * cos_a + dy * sin_a) / radius;
            let v = 0.5 + 0.5 * (-dx * sin_a + dy * cos_a) / (radius * squash);
            if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                continue;
            }
            let at = tex.to * Point::new(f64::from(u), f64::from(v));
            let s = tex.pixels.sample(at.x, at.y);
            let sa = s[3].clamp(0.0, 1.0);
            if sa <= 0.0 {
                continue;
            }
            let tinted = Paint {
                color: [
                    (s[0] / sa).clamp(0.0, 1.0) * paint.color[0],
                    (s[1] / sa).clamp(0.0, 1.0) * paint.color[1],
                    (s[2] / sa).clamp(0.0, 1.0) * paint.color[2],
                ],
                opacity: paint.opacity,
                transfer: paint.transfer,
            };
            tinted.lay(&mut data[(y * width + x) as usize], sa);
        }
    }
}

/// Evaluates a 5-stop custom colour map at `life` in `0..=1`.
fn custom_color_at(stops: &[[f32; 3]; 5], life: f32) -> [f32; 3] {
    let t = life.clamp(0.0, 1.0) * 4.0;
    let idx = (t.floor() as usize).min(3);
    let frac = t - idx as f32;
    let a = stops[idx];
    let b = stops[idx + 1];
    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * frac)
}

/// `particle-world`: emits 3D particles from an ellipsoidal producer, simulates
/// closed-form 3D physics, and projects them through a virtual perspective
/// camera, replacing the layer's pixels.
pub(crate) fn particle_world(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let rate = number(values, 0);
    let longevity = number(values, 1);
    let pos = [number(values, 2), number(values, 3), number(values, 4)];
    let rad = [
        number(values, 5).max(0.0),
        number(values, 6).max(0.0),
        number(values, 7).max(0.0),
    ];
    let velocity = number(values, 8);
    let gravity = number(values, 9);
    let g_vec = [number(values, 10), number(values, 11), number(values, 12)];
    let g_len = (g_vec[0] * g_vec[0] + g_vec[1] * g_vec[1] + g_vec[2] * g_vec[2]).sqrt();
    let pull = if g_len > 1e-5 {
        [
            gravity * g_vec[0] / g_len,
            gravity * g_vec[1] / g_len,
            gravity * g_vec[2] / g_len,
        ]
    } else {
        [0.0, gravity, 0.0]
    };
    let resistance = number(values, 13).max(0.0);
    let extra = number(values, 14);
    let extra_angle = number(values, 15).to_radians();
    let axis = [number(values, 16), number(values, 17), number(values, 18)];
    let axis_len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    let axis_dir = if axis_len > 1e-5 {
        [axis[0] / axis_len, axis[1] / axis_len, axis[2] / axis_len]
    } else {
        [0.0, 1.0, 0.0]
    };
    let birth_size = number(values, 19).max(0.0);
    let death_size = number(values, 20).max(0.0);
    let size_var = number(values, 21).clamp(0.0, 1.0);
    let max_opacity = number(values, 22).clamp(0.0, 1.0);
    let birth_color = rgb(values, 23);
    let death_color = rgb(values, 24);
    let custom_stops = [
        rgb(values, 25),
        rgb(values, 26),
        rgb(values, 27),
        rgb(values, 28),
        rgb(values, 29),
    ];
    let rot_speed = number(values, 30).to_radians();
    let init_rot = number(values, 31).to_radians();
    let cam_dist = number(values, 32).max(0.05);
    let cam_rx = number(values, 33).to_radians();
    let cam_ry = number(values, 34).to_radians();
    let cam_rz = number(values, 35).to_radians();
    let cam_fov = number(values, 36).clamp(5.0, 170.0).to_radians();
    let seed = number(values, 37).max(0.0) as u32;
    let animation = choice(values, 38);
    let shape = choice(values, 39);
    let color_map = choice(values, 40);
    let opacity_map = choice(values, 41);
    let transfer = choice(values, 42);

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
    if longevity <= 0.0 || now < 0.0 {
        *pixels = out;
        return;
    }

    let bounds = crate::distort::layer_box(pixels, space);
    let world_unit = bounds.width().max(1.0) as f32;
    let centre_layer = [bounds.center().x as f32, bounds.center().y as f32];
    let fov_scale = (22.5_f32.to_radians().tan()) / (0.5 * cam_fov).tan().max(1e-4);
    let [a, b, c, d, ..] = space.transform.as_coeffs();
    let grid_scale = ((a * d - b * c).abs().sqrt()) as f32;
    let axes = [[a as f32, b as f32], [c as f32, d as f32]];
    let grid_area = (f64::from(pixels.width()) * f64::from(pixels.height())).max(1.0);
    let axis_reach = f64::from(
        axes[0][0]
            .hypot(axes[0][1])
            .max(axes[1][0].hypot(axes[1][1])),
    );
    let texture = space.input.as_ref().map(|input| Texture::of(input, space));

    let project = |p3: [f32; 3]| -> Option<([f32; 2], [f32; 2], f32, f32)> {
        let r = rotate_3d(p3, cam_rx, cam_ry, cam_rz);
        let z_cam = r[2] + cam_dist;
        if z_cam <= 0.25 {
            return None;
        }
        let persp = ((cam_dist / z_cam) * fov_scale).min(2.5);
        let lx = centre_layer[0] + r[0] * persp * world_unit;
        let ly = centre_layer[1] + r[1] * persp * world_unit;
        let gp = space.transform * Point::new(f64::from(lx), f64::from(ly));
        Some(([gp.x as f32, gp.y as f32], [lx, ly], persp, z_cam))
    };

    let last_raw = births.at(now);
    if !last_raw.is_finite() || last_raw < 0.0 {
        *pixels = out;
        return;
    }
    let first = births.at(now - longevity).ceil().max(0.0) as u64;
    let last = last_raw.floor() as u64;
    let first = first.max(last.saturating_sub((MOST_PARTICLES - 1) as u64));

    struct Live {
        z_cam: f32,
        centre: [f32; 2],
        prev: [f32; 2],
        radius_px: f32,
        angle: f32,
        tilt: f32,
        paint: Paint,
    }
    let mut live: Vec<Live> = Vec::new();
    let mut used_overdraw = 0.0_f64;

    for i in (first..=last).rev() {
        let Some(born) = births.passes(i as f32) else {
            continue;
        };
        let age = now - born;
        if !(0.0..longevity).contains(&age) {
            continue;
        }
        let life = age / longevity;
        let draw = |n: u32| random(seed, i, n);

        // Uniform point inside the 3D emitter ellipsoid.
        let u_ang = draw(0) * std::f32::consts::TAU;
        let cos_phi = draw(1) * 2.0 - 1.0;
        let sin_phi = (1.0 - cos_phi * cos_phi).max(0.0).sqrt();
        let r_ell = draw(2).cbrt();
        let start = [
            pos[0] + rad[0] * r_ell * sin_phi * u_ang.cos(),
            pos[1] + rad[1] * r_ell * cos_phi,
            pos[2] + rad[2] * r_ell * sin_phi * u_ang.sin(),
        ];

        // Random unit 3D direction.
        let v_ang = draw(3) * std::f32::consts::TAU;
        let v_cos = draw(4) * 2.0 - 1.0;
        let v_sin = (1.0 - v_cos * v_cos).max(0.0).sqrt();
        let rand_dir = [v_sin * v_ang.cos(), v_cos, v_sin * v_ang.sin()];
        let spd_mag = velocity * (0.5 + draw(5));
        let vel = match animation {
            // Direction axis / Cone axis
            1 | 7 => {
                let spread = (extra.abs() * 0.35).min(1.5);
                let dx = axis_dir[0] + rand_dir[0] * spread;
                let dy = axis_dir[1] + rand_dir[1] * spread;
                let dz = axis_dir[2] + rand_dir[2] * spread;
                let l = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-5);
                [dx / l * spd_mag, dy / l * spd_mag, dz / l * spd_mag]
            }
            // Twirl / Twirly / Vortex
            2..=4 => {
                let swirl = extra_angle + age * (1.0 + extra.abs());
                let (s, c) = swirl.sin_cos();
                let rx = rand_dir[0] * c - rand_dir[2] * s;
                let rz = rand_dir[0] * s + rand_dir[2] * c;
                [rx * spd_mag, rand_dir[1] * spd_mag * 0.5, rz * spd_mag]
            }
            // Fire (upward buoyancy)
            5 => [
                rand_dir[0] * spd_mag * 0.3,
                -spd_mag.abs() * (0.5 + 0.5 * draw(6)),
                rand_dir[2] * spd_mag * 0.3,
            ],
            // Jet sideways
            6 => [
                spd_mag * (0.6 + 0.4 * draw(6)),
                rand_dir[1] * spd_mag * 0.3,
                rand_dir[2] * spd_mag * 0.3,
            ],
            // Explosive / Viscous / Fractal modes
            _ => [
                rand_dir[0] * spd_mag,
                rand_dir[1] * spd_mag,
                rand_dir[2] * spd_mag,
            ],
        };

        let p_now = flight_3d(start, vel, pull, resistance, age);
        let Some((centre, layer_now, persp, z_cam)) = project(p_now) else {
            continue;
        };
        let (prev, layer_prev) = if shape == 0 {
            let p_prev = flight_3d(start, vel, pull, resistance, (age - STREAK).max(0.0));
            project(p_prev).map_or((centre, layer_now), |(pt, lp, _, _)| (pt, lp))
        } else {
            (centre, layer_now)
        };

        let size_world = (birth_size + (death_size - birth_size) * life)
            * (1.0 + (draw(7) - 0.5) * 2.0 * size_var).max(0.0);
        let radius_px = size_world * 0.012 * world_unit * persp * grid_scale;
        let near_fade = ((z_cam - 0.25) / 0.30).clamp(0.0, 1.0);

        let opacity = max_opacity
            * near_fade
            * match opacity_map {
                // Fade in and out (default)
                0 => {
                    let fade_in = (life * 5.0).min(1.0);
                    let fade_out = ((1.0 - life) * 2.0).min(1.0);
                    fade_in * fade_out
                }
                // Constant
                1 => 1.0,
                // Fade out sharp
                2 => ((1.0 - life) * 5.0).min(1.0),
                // Fade out
                3 => 1.0 - life,
                // Fade in
                _ => life,
            };

        let color = match color_map {
            1 => custom_color_at(&custom_stops, life),
            2 => birth_color,
            _ => std::array::from_fn(|c| birth_color[c] + (death_color[c] - birth_color[c]) * life),
        };
        let angle = (draw(8) - 0.5) * 2.0 * init_rot + (draw(9) - 0.5) * 2.0 * rot_speed * age;
        let tilt = (draw(10) - 0.5) * std::f32::consts::PI + (draw(11) - 0.5) * rot_speed * age;

        let opacity = opacity.clamp(0.0, 1.0);
        let cost = if opacity <= 0.0 {
            0.0
        } else {
            match shape {
                0 => {
                    let dlx = f64::from(layer_now[0] - layer_prev[0]);
                    let dly = f64::from(layer_now[1] - layer_prev[1]);
                    let dgx = (a * dlx + c * dly).abs();
                    let dgy = (b * dlx + d * dly).abs();
                    let lw = f64::from(LINE_WIDTH) * f64::from(grid_scale);
                    overdraw_share(dgx + lw, dgy + lw, grid_area)
                }
                1 => {
                    let star_size = (radius_px * 2.0 / grid_scale.max(1e-4)).max(0.0);
                    let side = 2.0 * f64::from(STAR_REACH) * f64::from(star_size) * axis_reach;
                    overdraw_share(side, side, grid_area)
                }
                2..=8 => {
                    let side = 2.0 * f64::from(radius_px);
                    overdraw_share(side, side, grid_area)
                }
                _ => {
                    if texture.is_some() {
                        let side = 2.0 * f64::from(radius_px);
                        overdraw_share(side, side, grid_area)
                    } else {
                        0.0
                    }
                }
            }
        };
        if used_overdraw + cost > MOST_OVERDRAW {
            break;
        }
        used_overdraw += cost;
        if opacity > 0.0 {
            live.push(Live {
                z_cam,
                centre,
                prev,
                radius_px,
                angle,
                tilt,
                paint: Paint {
                    color,
                    opacity,
                    transfer,
                },
            });
        }
    }

    live.reverse();
    if transfer == 0 {
        live.sort_by(|a, b| b.z_cam.total_cmp(&a.z_cam));
    }

    for p in live {
        match shape {
            0 => streak_line(
                &mut out,
                [p.prev, p.centre],
                LINE_WIDTH * grid_scale,
                p.paint,
            ),
            1 => star(
                &mut out,
                p.centre,
                (p.radius_px * 2.0 / grid_scale.max(1e-4)).max(0.0),
                (axes, grid_scale),
                p.paint,
            ),
            2 | 8 => polygon_splat(&mut out, p.centre, p.radius_px, p.angle, p.tilt, 4, p.paint),
            3 => splat(&mut out, p.centre, p.radius_px, Shape::Disc, p.paint),
            4 | 6 => splat(&mut out, p.centre, p.radius_px, Shape::Faded, p.paint),
            5 => splat(&mut out, p.centre, p.radius_px, Shape::Bubble, p.paint),
            7 => polygon_splat(&mut out, p.centre, p.radius_px, p.angle, p.tilt, 3, p.paint),
            _ => {
                if let Some(tex) = &texture {
                    textured_quad_splat(
                        &mut out,
                        p.centre,
                        p.radius_px,
                        p.angle,
                        p.tilt,
                        tex,
                        p.paint,
                    );
                }
            }
        }
    }

    *pixels = out;
}

#[cfg(test)]
#[path = "../tests/unit/particles.rs"]
mod tests;
