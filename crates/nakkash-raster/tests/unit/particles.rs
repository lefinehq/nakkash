//! Unit tests for `src/particles.rs`.

use vello_cpu::kurbo::Affine;

use super::*;
use crate::style::Color;
use crate::total::TotalPiece;

use ParamValue::{Choice, Number, Point as At};

/// A particle system at the middle of a 64 by 64 frame at `time` seconds.
fn system(rate: f32, velocity: f32, gravity: f32, animation: u8, time: f64) -> Pixels {
    counted(rate, velocity, gravity, animation, time, None)
}

/// [`system`], its births following `births` when given.
fn counted(
    rate: f32,
    velocity: f32,
    gravity: f32,
    animation: u8,
    time: f64,
    births: Option<Total>,
) -> Pixels {
    let system = System {
        rate,
        velocity,
        gravity,
        animation,
        ..System::default()
    };
    system.draw(time, births, Affine::IDENTITY)
}

/// The parameters these tests vary of a system at the middle of a 64 by 64
/// frame, its particles living a second, born 4 px wide and white.
struct System {
    rate: f32,
    velocity: f32,
    gravity: f32,
    /// Degrees clockwise from up, for `direction` particles.
    direction: f32,
    animation: u8,
    size: f32,
    streak: f32,
    shape: u8,
}

impl Default for System {
    fn default() -> Self {
        System {
            rate: 1.0,
            velocity: 0.0,
            gravity: 0.0,
            direction: 90.0,
            animation: 1,
            size: 4.0,
            streak: STREAK,
            shape: 1,
        }
    }
}

impl System {
    /// What it draws at `time` through `transform`, its births following
    /// `births` when given.
    fn draw(&self, time: f64, births: Option<Total>, transform: Affine) -> Pixels {
        let values = [
            Number(self.rate),
            Number(1.0),
            At([32.0, 32.0]),
            Number(0.0),
            Number(0.0),
            Number(self.velocity),
            Number(self.gravity),
            Number(0.0),
            Number(self.direction),
            Number(0.0),
            Number(self.size),
            Number(self.size),
            Number(0.0),
            Number(1.0),
            ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
            ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
            Number(0.0),
            Number(self.streak),
            Number(0.0),
            Choice(self.animation),
            Choice(self.shape),
            Choice(1),
            Choice(0),
        ];
        let mut pixels = Pixels::transparent(64, 64);
        pixels.data_mut().fill([0.5, 0.5, 0.5, 1.0]);
        let space = Space {
            transform,
            bounds: None,
            frame: None,
            input: None,
            time,
            sound: None,
            outline: None,
            totals: births
                .into_iter()
                .map(|total| (0, std::sync::Arc::new(total)))
                .collect(),
            original: None,
        };
        particles(&mut pixels, &values, &space);
        pixels
    }
}

/// The `shape` choices, in the order the effect lists them.
const LINE: u8 = 3;
const STAR: u8 = 4;

#[test]
fn particles_replace_the_layer_and_none_are_born_before_time_starts() {
    let empty = system(10.0, 0.0, 0.0, 0, -1.0);
    assert!(empty.data().iter().all(|p| *p == [0.0; 4]));
}

#[test]
fn a_still_particle_sits_on_its_producer() {
    let still = system(10.0, 0.0, 0.0, 0, 0.5);
    assert!(still.get(32, 32)[3] > 0.9);
    assert_eq!(still.get(5, 5), [0.0; 4]);
}

#[test]
fn particles_fly_their_direction_and_fall_with_gravity() {
    // One particle a second, born at 0, flying right at 20 px a second.
    let right = system(1.0, 20.0, 0.0, 1, 0.5);
    assert!(right.get(42, 32)[3] > 0.9, "{:?}", right.get(42, 32));
    assert_eq!(right.get(32, 32), [0.0; 4]);
    // Still, but falling at 40 px a second each second: 5 px after 0.5 s.
    let falling = system(1.0, 0.0, 40.0, 1, 0.5);
    assert!(falling.get(32, 37)[3] > 0.9, "{:?}", falling.get(32, 37));
}

#[test]
fn a_vortex_without_extra_rises_in_a_line() {
    // One particle a second, born at 0: 0.5 s at 0.8 times 25 px a second.
    let vortex = system(1.0, 25.0, 0.0, 4, 0.5);
    assert!(vortex.get(32, 22)[3] > 0.9, "{:?}", vortex.get(32, 22));
    assert_eq!(vortex.get(32, 32), [0.0; 4]);
}

#[test]
fn the_same_frame_draws_the_same_particles() {
    assert_eq!(
        system(30.0, 15.0, 5.0, 0, 0.7),
        system(30.0, 15.0, 5.0, 0, 0.7)
    );
}

#[test]
fn resistance_slows_a_particle_towards_where_it_would_stop() {
    let at = flight([0.0, 0.0], [10.0, 0.0], 0.0, 2.0, 100.0);
    assert!((at[0] - 5.0).abs() < 1e-3, "{at:?}");
}

/// 1000 a second for 0.1 s, then none: a burst of 100.
fn burst() -> Total {
    Total::new(vec![
        TotalPiece {
            start: 0.0,
            total: 0.0,
            rate: 1000.0,
            slope: 0.0,
        },
        TotalPiece {
            start: 0.1,
            total: 100.0,
            rate: 0.0,
            slope: 0.0,
        },
    ])
}

/// A rate dropped to 0 stops births only: the burst lives out its second
/// of `longevity`, then is gone, whatever `rate` reads now.
#[rstest::rstest]
#[case::after_the_drop(0.5, true)]
#[case::near_its_end(1.05, true)]
#[case::after_its_longevity(1.2, false)]
fn a_burst_lives_out_its_longevity(#[case] time: f64, #[case] lit: bool) {
    let frame = counted(0.0, 0.0, 0.0, 0, time, Some(burst()));
    assert_eq!(frame.get(32, 32)[3] > 0.5, lit, "{:?}", frame.get(32, 32));
}

/// A total of a rate that holds draws what the rate alone draws.
#[test]
fn a_held_total_draws_as_the_rate_alone() {
    assert_eq!(
        counted(30.0, 15.0, 5.0, 0, 0.7, Some(Total::constant(30.0))),
        system(30.0, 15.0, 5.0, 0, 0.7)
    );
}

/// Half a pixel across and down: the producer at (32, 32) lands on the
/// middle of pixel (32, 32) of the grid.
fn on_pixels() -> Affine {
    Affine::translate((0.5, 0.5))
}

/// One particle born at 0 flying right at 240 px a second, drawn as a line
/// reaching back `streak` seconds, at 0.1 s through `transform` and
/// [`on_pixels`]: its head at x = 56.5 of the grid without a transform.
fn streak(streak: f32, size: f32, transform: Affine) -> Pixels {
    let system = System {
        velocity: 240.0,
        size,
        streak,
        shape: LINE,
        ..System::default()
    };
    system.draw(0.1, None, on_pixels() * transform)
}

/// The alpha of the pixels of row `y` from `x0` to `x1`, the end left out.
fn row(pixels: &Pixels, y: i64, xs: std::ops::Range<i64>) -> Vec<f32> {
    xs.map(|x| pixels.get(x, y)[3]).collect()
}

/// A line runs from where the particle was `streak` seconds before, 12 px
/// back at 240 px a second over 0.05 s, to where it is, one pixel wide.
#[test]
fn a_line_streaks_along_the_path_it_flew_over_its_streak() {
    let line = streak(0.05, 4.0, Affine::IDENTITY);
    // The row through the line's middle is full from x = 44.5 to 56.5.
    let middle = row(&line, 32, 44..57);
    assert!(middle.iter().all(|a| *a > 0.99), "{middle:?}");
    // Its round ends reach half a pixel past each end, and no further.
    assert_eq!(row(&line, 32, 0..44), vec![0.0; 44]);
    assert_eq!(row(&line, 32, 57..64), vec![0.0; 7]);
    // It is one pixel wide: the rows above and below the middle stay clear.
    assert_eq!(row(&line, 31, 0..64), vec![0.0; 64]);
    assert_eq!(row(&line, 33, 0..64), vec![0.0; 64]);
}

/// A longer streak reaches further back; one longer than the particle's
/// age reaches back to its birth only.
#[rstest::rstest]
#[case::a_frame(1.0 / 24.0, 46)]
#[case::past_its_birth(1.0, 32)]
fn a_line_reaches_no_further_back_than_its_birth(#[case] time: f32, #[case] tail: i64) {
    let line = streak(time, 4.0, Affine::IDENTITY);
    assert!(line.get(tail, 32)[3] > 0.99, "{:?}", line.get(tail, 32));
    assert_eq!(line.get(tail - 2, 32)[3], 0.0);
}

/// CC Particle Systems II greys the sizes out for lines: a line is the
/// same at any size.
#[test]
fn a_line_is_the_same_at_any_size() {
    assert_eq!(
        streak(0.05, 1.0, Affine::IDENTITY),
        streak(0.05, 40.0, Affine::IDENTITY)
    );
}

/// A line on a layer drawn at half its size is half a pixel wide: it
/// covers half of the pixels it crosses.
#[test]
fn a_line_thins_with_its_layer() {
    let half = Affine::translate((16.0, 16.0)) * Affine::scale(0.5);
    // Its head at 16 + 56 / 2 = 44, on the middle of row 32.
    let line = streak(0.05, 4.0, half);
    let crossing = (0..64).map(|y| line.get(40, y)[3]).sum::<f32>();
    assert!(line.get(40, 32)[3] > 0.0);
    assert!((crossing - 0.5).abs() < 1e-3, "{crossing}");
}

/// A line that has not moved is a dot one pixel across.
#[test]
fn a_still_line_is_a_dot() {
    let still = System {
        shape: LINE,
        ..System::default()
    }
    .draw(0.5, None, on_pixels());
    let lit: Vec<_> = (0..64 * 64)
        .filter(|i| still.get(i % 64, i / 64)[3] > 0.0)
        .collect();
    assert_eq!(lit, vec![32 * 64 + 32]);
}

/// A still star `size` 4 px at the middle, through `transform` and
/// [`on_pixels`].
fn sparkle(transform: Affine) -> Pixels {
    System {
        shape: STAR,
        ..System::default()
    }
    .draw(0.5, None, on_pixels() * transform)
}

/// A star's four rays run along the layer's axes, reaching twice its size
/// from its centre and fading to their tips; between them it is clear.
#[test]
fn a_star_has_four_rays_reaching_twice_its_size() {
    let star = sparkle(Affine::IDENTITY);
    let centre = star.get(32, 32)[3];
    assert!(centre > 0.99, "{centre}");
    for (x, y) in [(38, 32), (25, 32), (32, 38), (32, 25)] {
        let a = star.get(x, y)[3];
        assert!(a > 0.1 && a < centre, "({x}, {y}): {a}");
    }
    // Past its reach of 8 px, and off the rays, nothing.
    for (x, y) in [(41, 32), (22, 32), (32, 41), (36, 36), (28, 28)] {
        assert_eq!(star.get(x, y)[3], 0.0, "({x}, {y})");
    }
}

/// A star turns with its layer.
#[test]
fn a_star_turns_with_its_layer() {
    let turned = Affine::translate((32.0, 32.0))
        * Affine::rotate(std::f64::consts::FRAC_PI_4)
        * Affine::translate((-32.0, -32.0));
    let star = sparkle(turned);
    assert!(star.get(35, 35)[3] > 0.1, "{:?}", star.get(35, 35));
    assert_eq!(star.get(37, 32)[3], 0.0);
}

#[test]
fn particle_world_emits_3d_particles_and_advances_deterministically() {
    use crate::effect::Effect;
    let spec = crate::effect::EFFECTS
        .iter()
        .find(|e| e.name == "particle-world")
        .expect("particle-world spec");
    let defaults: Vec<ParamValue> = spec.params.iter().map(|p| p.default).collect();
    let mut vals = defaults.clone();
    // shape = faded-sphere (4), rate = 60, birth-size = 4.0, max-opacity = 1.0, opacity-map = constant (1)
    vals[0] = ParamValue::Number(60.0);
    vals[19] = ParamValue::Number(4.0);
    vals[20] = ParamValue::Number(4.0);
    vals[22] = ParamValue::Number(1.0);
    vals[39] = ParamValue::Choice(4);
    vals[41] = ParamValue::Choice(1);

    let run = |time: f64| {
        let mut pixels = Pixels::transparent(64, 64);
        let space = Space {
            bounds: Some(vello_cpu::kurbo::Rect::new(0.0, 0.0, 64.0, 64.0)),
            time,
            ..Space::default()
        };
        particle_world(&mut pixels, &vals, &space);
        pixels
    };
    let t0 = run(0.3);
    let t1 = run(0.6);
    let _ = Effect::new("particle-world", &[]).expect("valid default effect");
    assert!(
        t0.data().iter().any(|p| p[3] > 0.1),
        "t0 should draw particles"
    );
    assert!(
        t1.data().iter().any(|p| p[3] > 0.1),
        "t1 should draw particles"
    );
    assert_ne!(t0, t1);
    assert_eq!(t1, run(0.6));
}

#[test]
fn extended_particle_animations_and_polygon_shapes_draw_distinct_frames() {
    for anim in 2u8..=6 {
        let s = System {
            rate: 30.0,
            velocity: 25.0,
            animation: anim,
            ..Default::default()
        };
        let out = s.draw(0.4, None, Affine::IDENTITY);
        assert!(
            out.data().iter().any(|p| p[3] > 0.05),
            "animation {anim} drew nothing"
        );
    }
    for shape in 5u8..=10 {
        let s = System {
            rate: 25.0,
            velocity: 20.0,
            size: 10.0,
            shape,
            ..Default::default()
        };
        let out = s.draw(0.4, None, Affine::IDENTITY);
        assert!(
            out.data().iter().any(|p| p[3] > 0.05),
            "shape {shape} drew nothing"
        );
    }
}

/// One still textured quad of `particle-world` at the middle of a 64 by 64
/// frame, textured by `input`.
fn textured_quad(input: crate::effect::Input) -> Pixels {
    let spec = crate::effect::EFFECTS
        .iter()
        .find(|e| e.name == "particle-world")
        .expect("particle-world spec");
    let mut vals: Vec<ParamValue> = spec.params.iter().map(|p| p.default).collect();
    vals[0] = Number(1.0); // rate: one particle by 0.5 s
    vals[1] = Number(10.0); // longevity
    vals[5] = Number(0.0); // radius-x
    vals[6] = Number(0.0); // radius-y
    vals[7] = Number(0.0); // radius-z
    vals[8] = Number(0.0); // velocity: it stays on the producer
    vals[9] = Number(0.0); // gravity
    vals[19] = Number(30.0); // birth-size
    vals[20] = Number(30.0); // death-size
    vals[21] = Number(0.0); // size-variation
    vals[22] = Number(1.0); // max-opacity
    vals[30] = Number(0.0); // rotation-speed
    vals[31] = Number(0.0); // initial-rotation
    vals[39] = Choice(9); // textured-quad
    vals[40] = Choice(2); // birth colour throughout
    vals[41] = Choice(1); // constant opacity
    vals[23] = ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0));
    let mut pixels = Pixels::transparent(64, 64);
    let space = Space {
        bounds: Some(vello_cpu::kurbo::Rect::new(0.0, 0.0, 64.0, 64.0)),
        time: 0.5,
        input: Some(input),
        ..Space::default()
    };
    particle_world(&mut pixels, &vals, &space);
    pixels
}

/// A texture laid on a canvas far larger than its box: red in its box's
/// left half, green in the right, nothing elsewhere.
fn texture_in_a_corner() -> Pixels {
    let mut tex = Pixels::transparent(400, 400);
    let width = i64::from(tex.width());
    for (i, p) in tex.data_mut().iter_mut().enumerate() {
        let (x, y) = (i as i64 % width, i as i64 / width);
        if x < 16 && y < 16 {
            *p = if x < 8 {
                [1.0, 0.0, 0.0, 1.0]
            } else {
                [0.0, 1.0, 0.0, 1.0]
            };
        }
    }
    tex
}

#[test]
fn a_textured_quad_shows_its_texture_layers_box_not_the_whole_drawing() {
    let input = crate::effect::Input::new(
        texture_in_a_corner(),
        Some(vello_cpu::kurbo::Rect::new(0.0, 0.0, 16.0, 16.0)),
    );
    let out = textured_quad(input);
    let ink = |channel: usize| out.data().iter().filter(|p| p[channel] > 0.5).count();
    let (red, green) = (ink(0), ink(1));
    assert!(red > 20 && green > 20, "red {red}, green {green}");
    // Red on the quad's left, green on its right, as in the box.
    let width = i64::from(out.width());
    let mean_x = |channel: usize| {
        let xs: Vec<i64> = (0..out.data().len())
            .filter(|&i| out.data()[i][channel] > 0.5)
            .map(|i| i as i64 % width)
            .collect();
        xs.iter().sum::<i64>() as f64 / xs.len() as f64
    };
    assert!(mean_x(0) < mean_x(1));
}

#[test]
fn a_textured_quad_without_a_box_shows_the_whole_drawing() {
    let mut tex = Pixels::transparent(16, 16);
    tex.data_mut().fill([0.0, 0.0, 1.0, 1.0]);
    let out = textured_quad(crate::effect::Input::new(tex, None));
    assert!(out.data().iter().filter(|p| p[2] > 0.5).count() > 20);
}

fn alpha_sum(pixels: &Pixels) -> f64 {
    pixels.data().iter().map(|p| f64::from(p[3])).sum()
}

fn world_values(size_world: f32, shape: u8) -> Vec<ParamValue> {
    let spec = crate::effect::EFFECTS
        .iter()
        .find(|e| e.name == "particle-world")
        .expect("particle-world spec");
    let mut vals: Vec<ParamValue> = spec.params.iter().map(|p| p.default).collect();
    vals[0] = Number(1.0); // rate: one particle by 0.5 s
    vals[1] = Number(10.0); // longevity
    vals[5] = Number(0.0); // radius-x
    vals[6] = Number(0.0); // radius-y
    vals[7] = Number(0.0); // radius-z
    vals[8] = Number(0.0); // velocity
    vals[9] = Number(0.0); // gravity
    vals[19] = Number(size_world); // birth-size
    vals[20] = Number(size_world); // death-size
    vals[21] = Number(0.0); // size-variation
    vals[22] = Number(1.0); // max-opacity
    vals[23] = ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0));
    vals[30] = Number(0.0); // rotation-speed
    vals[31] = Number(0.0); // initial-rotation
    vals[39] = Choice(shape);
    vals[40] = Choice(2); // birth colour throughout
    vals[41] = Choice(1); // constant opacity
    vals
}

fn draw_world(
    vals: &[ParamValue],
    transform: Affine,
    input: Option<crate::effect::Input>,
) -> Pixels {
    let mut pixels = Pixels::transparent(64, 64);
    let space = Space {
        transform,
        bounds: Some(vello_cpu::kurbo::Rect::new(0.0, 0.0, 64.0, 64.0)),
        time: 0.5,
        input,
        ..Space::default()
    };
    particle_world(&mut pixels, vals, &space);
    pixels
}

#[test]
fn zero_size_particles_draw_nothing_for_every_sized_shape() {
    for shape in [0u8, 1, 2, 4, 5, 6, 7, 8, 9, 10] {
        let out = System {
            size: 0.0,
            shape,
            ..System::default()
        }
        .draw(0.5, None, on_pixels());
        assert_eq!(
            alpha_sum(&out),
            0.0,
            "particles shape {shape} drew alpha at size 0"
        );
    }

    let mut tex = Pixels::transparent(8, 8);
    tex.data_mut().fill([1.0, 1.0, 1.0, 1.0]);
    for shape in 1u8..=9 {
        let input = (shape == 9).then(|| crate::effect::Input::new(tex.clone(), None));
        let out = draw_world(&world_values(0.0, shape), Affine::IDENTITY, input);
        assert_eq!(
            alpha_sum(&out),
            0.0,
            "particle-world shape {shape} drew alpha at size 0"
        );
    }
}

#[test]
fn subpixel_particles_conserve_area_with_layer_scale() {
    for shape in [0u8, 1, 2, 6, 7] {
        for anchor in [[32.5, 32.5], [32.0, 32.0]] {
            let draw = |scale: f64| {
                let transform = Affine::translate((anchor[0], anchor[1]))
                    * Affine::scale(scale)
                    * Affine::translate((-32.0, -32.0));
                alpha_sum(
                    &System {
                        size: 0.4,
                        shape,
                        ..System::default()
                    }
                    .draw(0.5, None, transform),
                )
            };
            let (a1, a2, a4) = (draw(1.0), draw(2.0), draw(4.0));
            assert!(
                a1 > 0.0,
                "shape {shape} anchor {anchor:?} drew nothing at 1x"
            );
            let r2 = a2 / a1;
            let r4 = a4 / a2;
            // A `bubble` ring is only `0.2 * r` wide, so 4×4 midpoint quadrature
            // across a pixel-centred `r = 0.8` arc measures ~88% of exact ring area
            // (`r4 = 3.38`, while `r2 = 4.000` and corner-anchored `r4 = 4.000`).
            let range = if shape == 2 { 3.3..=4.4 } else { 3.6..=4.4 };
            assert!(
                range.contains(&r2) && range.contains(&r4),
                "shape {shape} anchor {anchor:?}: a1={a1:.5} a2={a2:.5} a4={a4:.5} r2={r2:.3} r4={r4:.3}"
            );
        }
    }
}

#[test]
fn subpixel_particle_world_shapes_draw_below_old_floor_and_scale() {
    // On a 64x64 layer, radius_px = size_world * 0.012 * 64.0 * grid_scale.
    let size_world = 0.25 / (0.012 * 64.0);
    let mut tex = Pixels::transparent(8, 8);
    tex.data_mut().fill([1.0, 1.0, 1.0, 1.0]);
    for shape in [7u8, 8, 9] {
        let vals = world_values(size_world, shape);
        let draw = |scale: f64| {
            let transform = Affine::translate((32.0, 32.0))
                * Affine::scale(scale)
                * Affine::translate((-32.0, -32.0));
            let input = (shape == 9).then(|| crate::effect::Input::new(tex.clone(), None));
            alpha_sum(&draw_world(&vals, transform, input))
        };
        let (a1, a2) = (draw(1.0), draw(2.0));
        assert!(
            a1 > 0.0,
            "particle-world shape {shape} drew nothing below 0.35 px"
        );
        let ratio = a2 / a1;
        assert!(
            (3.6..=4.4).contains(&ratio),
            "particle-world shape {shape}: a1={a1:.5} a2={a2:.5} ratio={ratio:.3}"
        );
    }
}

#[test]
fn small_faded_particle_matches_twice_resolution_averaged() {
    let values = [
        Number(1.0),
        Number(1.0),
        At([32.0, 32.0]),
        Number(0.0),
        Number(0.0),
        Number(0.0),
        Number(0.0),
        Number(0.0),
        Number(90.0),
        Number(0.0),
        Number(1.0),
        Number(1.0),
        Number(0.0),
        Number(1.0),
        ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
        ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
        Number(0.0),
        Number(STREAK),
        Number(0.0),
        Choice(1),
        Choice(0), // Faded
        Choice(1),
        Choice(0),
    ];
    let run = |w: u16, h: u16, transform: Affine| {
        let mut pixels = Pixels::transparent(w, h);
        let space = Space {
            transform,
            time: 0.5,
            ..Space::default()
        };
        particles(&mut pixels, &values, &space);
        pixels
    };
    let one = run(
        64,
        64,
        Affine::translate((32.3, 32.7)) * Affine::translate((-32.0, -32.0)),
    );
    let two = run(
        128,
        128,
        Affine::translate((64.6, 65.4)) * Affine::scale(2.0) * Affine::translate((-32.0, -32.0)),
    );
    let mut worst = 0.0_f32;
    for y in 0..64 {
        for x in 0..64 {
            let p1 = one.get(x, y);
            for (c, &p1c) in p1.iter().enumerate() {
                let avg = (two.get(2 * x, 2 * y)[c]
                    + two.get(2 * x + 1, 2 * y)[c]
                    + two.get(2 * x, 2 * y + 1)[c]
                    + two.get(2 * x + 1, 2 * y + 1)[c])
                    * 0.25;
                worst = worst.max((p1c - avg).abs());
            }
        }
    }
    assert!(
        worst * 255.0 <= 4.0,
        "1x vs 2x averaged differed by {:.2} levels",
        worst * 255.0
    );
}

#[test]
fn fine_particles_above_20k_draw_without_old_count_truncation() {
    // 30,000 live 1 px discs on a 64x64 frame: overdraw is 7.32 < MOST_OVERDRAW.
    // Particle i in 0..10,000 has age > 2/3 s, travelling past x = 33.3 px;
    // the newest 20,000 stop at x <= 33.33 px.
    let values = [
        Number(30_000.0),
        Number(1.0),
        At([0.0, 32.0]),
        Number(0.0),
        Number(0.0),
        Number(50.0),
        Number(0.0),
        Number(0.0),
        Number(90.0),
        Number(0.0),
        Number(1.0),
        Number(1.0),
        Number(0.0),
        Number(1.0),
        ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
        ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
        Number(0.0),
        Number(STREAK),
        Number(0.0),
        Choice(1), // Direction
        Choice(1), // Disc
        Choice(1), // Constant opacity
        Choice(0), // Over
    ];
    let mut pixels = Pixels::transparent(64, 64);
    let space = Space {
        transform: on_pixels(),
        time: 1.0,
        ..Space::default()
    };
    particles(&mut pixels, &values, &space);
    assert!(
        pixels.get(45, 32)[3] > 0.9,
        "older particle beyond 20,000 cap did not draw: {:?}",
        pixels.get(45, 32)
    );
    assert_eq!(pixels.get(55, 32), [0.0; 4]);
}

#[test]
fn overdraw_budget_caps_giant_particles_and_leaves_out_the_oldest() {
    // Each 64x64 disc has overdraw cost 1.0, so MOST_OVERDRAW (20.0) keeps only
    // the newest 20 of 100 live particles.
    let values_moving = [
        Number(100.0),
        Number(1.0),
        At([0.0, 32.0]),
        Number(0.0),
        Number(0.0),
        Number(100.0),
        Number(0.0),
        Number(0.0),
        Number(90.0),
        Number(0.0),
        Number(64.0),
        Number(64.0),
        Number(0.0),
        Number(1.0),
        ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
        ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
        Number(0.0),
        Number(STREAK),
        Number(0.0),
        Choice(1), // Direction
        Choice(1), // Disc
        Choice(1), // Constant opacity
        Choice(0), // Over
    ];
    let mut moving = Pixels::transparent(64, 64);
    particles(
        &mut moving,
        &values_moving,
        &Space {
            transform: on_pixels(),
            time: 1.0,
            ..Space::default()
        },
    );
    assert!(moving.get(10, 32)[3] > 0.99, "{:?}", moving.get(10, 32));
    assert_eq!(moving.get(55, 32), [0.0; 4]);

    let mut values_add = values_moving;
    values_add[2] = At([32.0, 32.0]);
    values_add[5] = Number(0.0);
    values_add[13] = Number(0.02);
    values_add[22] = Choice(2); // Add
    let mut stacked = Pixels::transparent(64, 64);
    particles(
        &mut stacked,
        &values_add,
        &Space {
            transform: on_pixels(),
            time: 1.0,
            ..Space::default()
        },
    );
    let alpha = stacked.get(32, 32)[3];
    assert!(
        (0.38..=0.42).contains(&alpha),
        "expected ~20 * 0.02 = 0.40 alpha, got {alpha}"
    );
}

#[test]
fn overdraw_budget_is_invariant_under_supersampling() {
    // 80 particles of size 40 on 64x64 have cost 1600/4096 = 0.390625 each
    // (total 31.25 > MOST_OVERDRAW), so exactly 51 survive at both 1x and 2x.
    let values = [
        Number(80.0),
        Number(1.0),
        At([32.0, 32.0]),
        Number(0.0),
        Number(0.0),
        Number(20.0),
        Number(0.0),
        Number(0.0),
        Number(90.0),
        Number(0.0),
        Number(40.0),
        Number(40.0),
        Number(0.0),
        Number(0.05),
        ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
        ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
        Number(0.0),
        Number(STREAK),
        Number(0.0),
        Choice(0), // Explosive
        Choice(0), // Faded
        Choice(1), // Constant opacity
        Choice(0), // Over
    ];
    let run = |w: u16, h: u16, scale: f64| {
        let mut pixels = Pixels::transparent(w, h);
        particles(
            &mut pixels,
            &values,
            &Space {
                transform: Affine::scale(scale),
                time: 1.0,
                ..Space::default()
            },
        );
        pixels
    };
    let one = run(64, 64, 1.0);
    let two = run(128, 128, 2.0);
    let mut worst = 0.0_f32;
    for y in 0..64 {
        for x in 0..64 {
            let p1 = one.get(x, y);
            for (c, &p1c) in p1.iter().enumerate() {
                let avg = (two.get(2 * x, 2 * y)[c]
                    + two.get(2 * x + 1, 2 * y)[c]
                    + two.get(2 * x, 2 * y + 1)[c]
                    + two.get(2 * x + 1, 2 * y + 1)[c])
                    * 0.25;
                worst = worst.max((p1c - avg).abs());
            }
        }
    }
    assert!(
        worst * 255.0 <= 4.0,
        "1x vs 2x averaged differed by {:.2} levels",
        worst * 255.0
    );
}

#[test]
fn particle_world_respects_overdraw_budget_and_keeps_newest() {
    let mut vals = world_values(100.0, 4); // FadedSphere, radius_px > 64 -> cost 1.0 each
    vals[0] = Number(100.0); // rate
    vals[1] = Number(1.0); // longevity
    vals[22] = Number(0.02); // max-opacity
    vals[42] = Choice(2); // transfer = add
    let mut pixels = Pixels::transparent(64, 64);
    let space = Space {
        bounds: Some(vello_cpu::kurbo::Rect::new(0.0, 0.0, 64.0, 64.0)),
        time: 1.0,
        ..Space::default()
    };
    particle_world(&mut pixels, &vals, &space);
    let alpha = pixels.get(32, 32)[3];
    assert!(
        (0.35..=0.45).contains(&alpha),
        "expected ~20 * 0.02 ≈ 0.39 alpha, got {alpha}"
    );
}
